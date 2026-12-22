import { loadRnnoise, RnnoiseWorkletNode } from '@sapphi-red/web-noise-suppressor';
import rnnoiseWorkletUrl from '@sapphi-red/web-noise-suppressor/rnnoiseWorklet.js?url';
import rnnoiseWasmUrl from '@sapphi-red/web-noise-suppressor/rnnoise.wasm?url';
import rnnoiseSimdWasmUrl from '@sapphi-red/web-noise-suppressor/rnnoise_simd.wasm?url';
import { NoiseSuppressionLevel } from '../types/mirage';

let cachedWasmPromise: Promise<ArrayBuffer> | null = null;

function getRnnoiseWasmBinary(): Promise<ArrayBuffer> {
  if (!cachedWasmPromise) {
    cachedWasmPromise = loadRnnoise({
      url: rnnoiseWasmUrl,
      simdUrl: rnnoiseSimdWasmUrl,
    })
      .then((buf) => {
        const bytes = new Uint8Array(buf);
        if (
          bytes.byteLength < 8 ||
          bytes[0] !== 0x00 ||
          bytes[1] !== 0x61 ||
          bytes[2] !== 0x73 ||
          bytes[3] !== 0x6d
        ) {
          throw new Error(`Invalid RNNoise WASM binary (${bytes.byteLength} bytes)`);
        }
        return buf;
      })
      .catch((err) => {
        cachedWasmPromise = null;
        throw err;
      });
  }
  return cachedWasmPromise;
}

function gainsForLevel(level: NoiseSuppressionLevel): { dry: number; wet: number } {
  switch (level) {
    case 'off':
      return { dry: 1.0, wet: 0.0 };
    case 'soft':
      // Phase-aligned gentle dry blend (6% dry / 94% RNNoise => ~ -24 dB floor instead of raw noise leak)
      return { dry: 0.06, wet: 0.94 };
    case 'max':
      return { dry: 0.0, wet: 1.0 };
  }
}

function lowpassFreqForLevel(level: NoiseSuppressionLevel): number {
  switch (level) {
    case 'off':
      return 22000;
    case 'soft':
      return 11500;
    case 'max':
      return 10000;
  }
}

export interface SpeechGateParams {
  thresholdDb: number;
  floorGain: number;
  attackMs: number;
  holdMs: number;
  releaseMs: number;
}

export const SPEECH_GATE_PROCESSOR_NAME = 'mirage-speech-gate';

export function gateParamsForLevel(level: NoiseSuppressionLevel): SpeechGateParams {
  switch (level) {
    case 'off':
      return { thresholdDb: -100, floorGain: 1.0, attackMs: 2, holdMs: 50, releaseMs: 40 };
    case 'soft':
      return { thresholdDb: -46, floorGain: 0.28, attackMs: 5, holdMs: 170, releaseMs: 90 };
    case 'max':
      return { thresholdDb: -40, floorGain: 0.04, attackMs: 5, holdMs: 170, releaseMs: 90 };
  }
}

export const SPEECH_GATE_WORKLET_CODE = `
class MirageSpeechGateProcessor extends AudioWorkletProcessor {
  constructor(options) {
    super();
    const p = (options && options.processorOptions) || {};
    this.sr = typeof sampleRate === 'number' && sampleRate > 0 ? sampleRate : 48000;
    this.gain = 1.0;
    this.holdLeft = 0;
    this.applyParams(p);
    this.port.onmessage = (ev) => {
      if (ev && ev.data) this.applyParams(ev.data);
    };
  }
  applyParams(p) {
    this.thresholdDb = typeof p.thresholdDb === 'number' ? p.thresholdDb : -46;
    this.floorGain = typeof p.floorGain === 'number' ? p.floorGain : 0.28;
    const attackMs = typeof p.attackMs === 'number' && p.attackMs > 0 ? p.attackMs : 5;
    const holdMs = typeof p.holdMs === 'number' && p.holdMs >= 0 ? p.holdMs : 170;
    const releaseMs = typeof p.releaseMs === 'number' && p.releaseMs > 0 ? p.releaseMs : 90;
    this.attackCoeff = 1 - Math.exp(-1 / ((attackMs / 1000) * this.sr));
    this.releaseCoeff = 1 - Math.exp(-1 / ((releaseMs / 1000) * this.sr));
    this.holdSamples = Math.round((holdMs / 1000) * this.sr);
  }
  process(inputs, outputs) {
    const inp = inputs && inputs[0] && inputs[0][0];
    const out = outputs && outputs[0] && outputs[0][0];
    if (!inp || !out) return true;
    const n = inp.length;
    if (this.floorGain >= 0.999) {
      out.set(inp);
      this.gain = 1.0;
      return true;
    }
    let sq = 0;
    for (let i = 0; i < n; i++) {
      const s = inp[i];
      sq += s * s;
    }
    const rms = Math.sqrt(sq / n);
    const db = 20 * Math.log10(rms + 1e-12);
    let target;
    if (db >= this.thresholdDb) {
      this.holdLeft = this.holdSamples;
      target = 1.0;
    } else if (this.holdLeft > 0) {
      this.holdLeft = Math.max(0, this.holdLeft - n);
      target = 1.0;
    } else {
      target = this.floorGain;
    }
    const coeff = target > this.gain ? this.attackCoeff : this.releaseCoeff;
    let g = this.gain;
    for (let i = 0; i < n; i++) {
      g += (target - g) * coeff;
      out[i] = inp[i] * g;
    }
    this.gain = g;
    return true;
  }
}
registerProcessor('${SPEECH_GATE_PROCESSOR_NAME}', MirageSpeechGateProcessor);
`;

async function resumeContextWithTimeout(ctx: AudioContext, timeoutMs = 3000): Promise<void> {
  if (ctx.state === 'running') return;
  let timer: number | undefined;
  try {
    await Promise.race([
      ctx.resume(),
      new Promise<never>((_, reject) => {
        timer = window.setTimeout(
          () => reject(new Error(`AudioContext.resume() timed out after ${timeoutMs}ms`)),
          timeoutMs
        );
      }),
    ]);
  } finally {
    if (timer !== undefined) {
      window.clearTimeout(timer);
    }
  }
}

/**
 * Real-time 48 kHz Xiph RNNoise AudioWorklet + WASM pipeline for WebRTC voice/video calls.
 * Mirrors Telegram Desktop / tgcalls APM flow: explicit mono downmix -> 90 Hz high-pass ->
 * voice-band low-pass -> RNNoise 480-sample neural frames -> latency-aligned wet/dry mix ->
 * zero-allocation smooth speech gate -> gentle speech compressor/limiter.
 */
export class RnnoiseCallPipeline {
  private readonly ctx: AudioContext;
  private readonly source: MediaStreamAudioSourceNode;
  private readonly dryAnalyser: AnalyserNode;
  private readonly highpass: BiquadFilterNode;
  private readonly lowpass: BiquadFilterNode;
  private readonly dryDelay: DelayNode;
  private readonly rnnoiseNode: RnnoiseWorkletNode;
  private readonly gateNode: AudioWorkletNode | null;
  private readonly dryGain: GainNode;
  private readonly wetGain: GainNode;
  private readonly mixGain: GainNode;
  private readonly compressor: DynamicsCompressorNode;
  private readonly destination: MediaStreamAudioDestinationNode;
  public readonly analyser: AnalyserNode;
  public readonly outputStream: MediaStream;
  public readonly outputTrack: MediaStreamTrack;
  private readonly dryBuf = new Float32Array(256);
  private readonly wetBuf = new Float32Array(256);
  private destroyed = false;
  private workletFaulted = false;
  private lastResumeAttemptMs = 0;

  private constructor(
    ctx: AudioContext,
    source: MediaStreamAudioSourceNode,
    dryAnalyser: AnalyserNode,
    highpass: BiquadFilterNode,
    lowpass: BiquadFilterNode,
    dryDelay: DelayNode,
    rnnoiseNode: RnnoiseWorkletNode,
    gateNode: AudioWorkletNode | null,
    dryGain: GainNode,
    wetGain: GainNode,
    mixGain: GainNode,
    compressor: DynamicsCompressorNode,
    analyser: AnalyserNode,
    destination: MediaStreamAudioDestinationNode
  ) {
    this.ctx = ctx;
    this.source = source;
    this.dryAnalyser = dryAnalyser;
    this.highpass = highpass;
    this.lowpass = lowpass;
    this.dryDelay = dryDelay;
    this.rnnoiseNode = rnnoiseNode;
    this.gateNode = gateNode;
    this.dryGain = dryGain;
    this.wetGain = wetGain;
    this.mixGain = mixGain;
    this.compressor = compressor;
    this.analyser = analyser;
    this.destination = destination;
    this.outputStream = destination.stream;
    this.outputTrack = destination.stream.getAudioTracks()[0];
  }

  static async create(
    rawStream: MediaStream,
    initialLevel: NoiseSuppressionLevel,
    onDiagLog?: (line: string) => void
  ): Promise<RnnoiseCallPipeline | null> {
    if (rawStream.getAudioTracks().length === 0) return null;
    if (typeof AudioContext === 'undefined' || typeof AudioWorkletNode === 'undefined') {
      return null;
    }

    let ctx: AudioContext | null = null;
    let gateBlobUrl: string | null = null;
    try {
      const wasmBinary = await getRnnoiseWasmBinary();
      ctx = new AudioContext({ sampleRate: 48000, latencyHint: 'interactive' });
      await resumeContextWithTimeout(ctx, 3000);
      await ctx.audioWorklet.addModule(rnnoiseWorkletUrl);

      let gateNode: AudioWorkletNode | null = null;
      try {
        gateBlobUrl = URL.createObjectURL(
          new Blob([SPEECH_GATE_WORKLET_CODE], { type: 'application/javascript' })
        );
        await ctx.audioWorklet.addModule(gateBlobUrl);
        gateNode = new AudioWorkletNode(ctx, SPEECH_GATE_PROCESSOR_NAME, {
          numberOfInputs: 1,
          numberOfOutputs: 1,
          outputChannelCount: [1],
          processorOptions: gateParamsForLevel(initialLevel),
        });
      } catch (gateErr) {
        onDiagLog?.(`SpeechGate worklet skipped: ${String(gateErr)}`);
      } finally {
        if (gateBlobUrl) {
          URL.revokeObjectURL(gateBlobUrl);
          gateBlobUrl = null;
        }
      }

      const source = ctx.createMediaStreamSource(rawStream);
      const dryAnalyser = ctx.createAnalyser();
      dryAnalyser.fftSize = 256;

      const highpass = ctx.createBiquadFilter();
      highpass.type = 'highpass';
      highpass.frequency.value = 90;
      highpass.Q.value = 0.707;
      // Force mono downmix BEFORE splitting to dryDelay & RNNoise so stereo WASAPI mics never leak raw R-channel noise
      highpass.channelCount = 1;
      highpass.channelCountMode = 'explicit';
      highpass.channelInterpretation = 'speakers';

      const lowpass = ctx.createBiquadFilter();
      lowpass.type = 'lowpass';
      lowpass.frequency.value = lowpassFreqForLevel(initialLevel);
      lowpass.Q.value = 0.707;
      lowpass.channelCount = 1;
      lowpass.channelCountMode = 'explicit';

      // Exact measured worklet latency: 512-sample ring buffer + 480-sample STFT overlap-add = 992 samples (20.67 ms at 48 kHz)
      const effectiveRate = ctx.sampleRate || 48000;
      const wetLatencySec = 992 / effectiveRate;
      const dryDelay = ctx.createDelay(0.1);
      dryDelay.delayTime.value = initialLevel === 'off' ? 0 : wetLatencySec;

      const rnnoiseNode = new RnnoiseWorkletNode(ctx, {
        maxChannels: 1,
        wasmBinary: wasmBinary.slice(0),
      });

      const { dry, wet } = gainsForLevel(initialLevel);
      const dryGain = ctx.createGain();
      const wetGain = ctx.createGain();
      const mixGain = ctx.createGain();
      dryGain.gain.setValueAtTime(dry, ctx.currentTime);
      wetGain.gain.setValueAtTime(wet, ctx.currentTime);
      mixGain.gain.setValueAtTime(1.0, ctx.currentTime);

      // Post-RNNoise gentle voice compressor/leveler
      const compressor = ctx.createDynamicsCompressor();
      compressor.threshold.setValueAtTime(-22, ctx.currentTime);
      compressor.knee.setValueAtTime(18, ctx.currentTime);
      compressor.ratio.setValueAtTime(3.5, ctx.currentTime);
      compressor.attack.setValueAtTime(0.005, ctx.currentTime);
      compressor.release.setValueAtTime(0.14, ctx.currentTime);

      const analyser = ctx.createAnalyser();
      analyser.fftSize = 256;

      const destination = ctx.createMediaStreamDestination();
      destination.channelCount = 1;
      destination.channelCountMode = 'explicit';

      source.connect(dryAnalyser);
      source.connect(highpass);
      highpass.connect(lowpass);

      lowpass.connect(dryDelay);
      dryDelay.connect(dryGain);
      dryGain.connect(mixGain);

      lowpass.connect(rnnoiseNode);
      rnnoiseNode.connect(wetGain);
      wetGain.connect(mixGain);

      if (gateNode) {
        mixGain.connect(gateNode);
        gateNode.connect(compressor);
      } else {
        mixGain.connect(compressor);
      }
      compressor.connect(analyser);
      compressor.connect(destination);

      if (destination.stream.getAudioTracks().length === 0) {
        throw new Error('MediaStreamAudioDestinationNode produced no audio track');
      }

      const pipeline = new RnnoiseCallPipeline(
        ctx,
        source,
        dryAnalyser,
        highpass,
        lowpass,
        dryDelay,
        rnnoiseNode,
        gateNode,
        dryGain,
        wetGain,
        mixGain,
        compressor,
        analyser,
        destination
      );

      ctx.onstatechange = () => {
        pipeline.ensureRunning();
      };

      rnnoiseNode.onprocessorerror = (ev) => {
        pipeline.workletFaulted = true;
        const msg = `RNNoise AudioWorklet processor error: ${String(ev)}`;
        console.warn('[MirageAudio]', msg);
        onDiagLog?.(msg);
        if (!pipeline.destroyed && ctx && ctx.state !== 'closed') {
          const now = ctx.currentTime;
          lowpass.frequency.setTargetAtTime(22000, now, 0.01);
          dryDelay.delayTime.setTargetAtTime(0, now, 0.01);
          dryGain.gain.setTargetAtTime(1.0, now, 0.01);
          wetGain.gain.setTargetAtTime(0.0, now, 0.01);
          gateNode?.port.postMessage(gateParamsForLevel('off'));
        }
      };

      onDiagLog?.(
        `RNNoise AudioWorklet init OK (sr=${effectiveRate}Hz, level=${initialLevel}, gate=${gateNode ? '1' : '0'}, mono=1)`
      );
      return pipeline;
    } catch (err) {
      if (gateBlobUrl) {
        URL.revokeObjectURL(gateBlobUrl);
      }
      const msg = err instanceof Error ? err.message : String(err);
      console.warn('[MirageAudio] RNNoise AudioWorklet init failed, using browser fallback:', err);
      onDiagLog?.(`RNNoise AudioWorklet init ERR: ${msg}`);
      if (ctx) {
        void ctx.close().catch(() => {});
      }
      return null;
    }
  }

  measureNoiseReduction(): { inDb: number; outDb: number; reductionDb: number } {
    if (this.destroyed) {
      return { inDb: -96, outDb: -96, reductionDb: 0 };
    }
    this.dryAnalyser.getFloatTimeDomainData(this.dryBuf);
    this.analyser.getFloatTimeDomainData(this.wetBuf);
    let inSq = 0;
    let outSq = 0;
    for (let i = 0; i < this.dryBuf.length; i++) {
      const a = this.dryBuf[i];
      const b = this.wetBuf[i];
      inSq += a * a;
      outSq += b * b;
    }
    const inDb = 20 * Math.log10(Math.sqrt(inSq / this.dryBuf.length) + 1e-6);
    const outDb = 20 * Math.log10(Math.sqrt(outSq / this.wetBuf.length) + 1e-6);
    return {
      inDb: Number(inDb.toFixed(1)),
      outDb: Number(outDb.toFixed(1)),
      reductionDb: Number((inDb - outDb).toFixed(1)),
    };
  }

  ensureRunning(): void {
    if (this.destroyed || this.ctx.state === 'closed') return;
    if (this.ctx.state === 'suspended') {
      const now = Date.now();
      if (now - this.lastResumeAttemptMs >= 1000) {
        this.lastResumeAttemptMs = now;
        void this.ctx.resume().catch(() => {});
      }
    }
  }

  setLevel(level: NoiseSuppressionLevel): void {
    if (this.destroyed || this.ctx.state === 'closed') return;
    this.ensureRunning();
    const now = this.ctx.currentTime;
    if (this.workletFaulted) {
      this.lowpass.frequency.setTargetAtTime(22000, now, 0.015);
      this.dryDelay.delayTime.setTargetAtTime(0, now, 0.015);
      this.dryGain.gain.setTargetAtTime(1.0, now, 0.015);
      this.wetGain.gain.setTargetAtTime(0.0, now, 0.015);
      this.gateNode?.port.postMessage(gateParamsForLevel('off'));
      return;
    }
    const { dry, wet } = gainsForLevel(level);
    const delaySec = level === 'off' ? 0 : 992 / (this.ctx.sampleRate || 48000);
    this.lowpass.frequency.setTargetAtTime(lowpassFreqForLevel(level), now, 0.015);
    this.dryDelay.delayTime.setTargetAtTime(delaySec, now, 0.015);
    this.dryGain.gain.setTargetAtTime(dry, now, 0.015);
    this.wetGain.gain.setTargetAtTime(wet, now, 0.015);
    this.gateNode?.port.postMessage(gateParamsForLevel(level));
  }

  destroy(): void {
    if (this.destroyed) return;
    this.destroyed = true;
    this.ctx.onstatechange = null;
    this.rnnoiseNode.onprocessorerror = null;
    try {
      this.source.disconnect();
      this.dryAnalyser.disconnect();
      this.highpass.disconnect();
      this.lowpass.disconnect();
      this.dryDelay.disconnect();
      this.dryGain.disconnect();
      this.wetGain.disconnect();
      this.mixGain.disconnect();
      this.gateNode?.disconnect();
      this.compressor.disconnect();
      this.analyser.disconnect();
      this.destination.disconnect();
      this.rnnoiseNode.disconnect();
      this.rnnoiseNode.destroy();
    } catch {
      // ignore disconnect errors during teardown
    }
    this.outputTrack?.stop();
    if (this.ctx.state !== 'closed') {
      void this.ctx.close().catch(() => {});
    }
  }
}
