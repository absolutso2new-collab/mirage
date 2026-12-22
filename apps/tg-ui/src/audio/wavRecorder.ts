export interface ActiveRecording {
  stop: () => Promise<RecordingResult>;
  cancel: () => void;
  getDurationSecs: () => number;
}

export interface RecordingResult {
  wavBase64: string;
  blobUrl: string;
  durationSecs: number;
  rms: number;
}

export type MicRecordingOptions =
  | string
  | {
      deviceId?: string | null;
      disableBrowserNs?: boolean;
    };

const PCM_CAPTURE_WORKLET_SOURCE = `
class MiragePcmCaptureProcessor extends AudioWorkletProcessor {
  process(inputs) {
    const input = inputs[0];
    if (input && input[0] && input[0].length > 0) {
      const copy = new Float32Array(input[0]);
      this.port.postMessage(copy, [copy.buffer]);
    }
    return true;
  }
}
registerProcessor('mirage-pcm-capture', MiragePcmCaptureProcessor);
`;

/**
 * Encodes float32 PCM samples (-1.0 to 1.0) into a standard 16-bit PCM mono WAV file buffer.
 */
export function encodeWavPCM16Mono(samples: Float32Array, sampleRate: number): Uint8Array {
  const numSamples = samples.length;
  const dataBytes = numSamples * 2;
  const buffer = new ArrayBuffer(44 + dataBytes);
  const view = new DataView(buffer);

  const writeString = (offset: number, str: string) => {
    for (let i = 0; i < str.length; i++) {
      view.setUint8(offset + i, str.charCodeAt(i));
    }
  };

  writeString(0, 'RIFF');
  view.setUint32(4, 36 + dataBytes, true);
  writeString(8, 'WAVE');

  writeString(12, 'fmt ');
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, 1, true);
  view.setUint32(24, sampleRate, true);
  view.setUint32(28, sampleRate * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, 16, true);

  writeString(36, 'data');
  view.setUint32(40, dataBytes, true);

  let offset = 44;
  for (let i = 0; i < numSamples; i++) {
    const s = Math.max(-1, Math.min(1, samples[i]));
    const s16 = s < 0 ? s * 0x8000 : s * 0x7fff;
    view.setInt16(offset, Math.round(s16), true);
    offset += 2;
  }

  return new Uint8Array(buffer);
}

/**
 * Starts recording from microphone using off-main-thread AudioWorklet (48 kHz mono)
 * with silent sink gain and optional raw capture (browser NS off) for Rust RNNoise.
 */
export async function startMicRecording(options?: MicRecordingOptions): Promise<ActiveRecording> {
  const deviceId = typeof options === 'string' ? options : options?.deviceId ?? undefined;
  const disableBrowserNs = typeof options === 'object' ? Boolean(options?.disableBrowserNs) : false;

  const audioConstraints: MediaTrackConstraints = {
    sampleRate: { ideal: 48000 },
    channelCount: { ideal: 1 },
    echoCancellation: !disableBrowserNs,
    noiseSuppression: !disableBrowserNs,
    autoGainControl: true,
    ...(deviceId ? { deviceId: { ideal: deviceId } } : {}),
  };

  const stream = await navigator.mediaDevices.getUserMedia({
    audio: audioConstraints,
    video: false,
  });

  const AudioContextClass =
    window.AudioContext ||
    (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;

  let audioCtx: AudioContext | null = null;
  let source: MediaStreamAudioSourceNode | null = null;
  let silentGain: GainNode | null = null;
  const chunks: Float32Array[] = [];
  const startTime = Date.now();
  let stopped = false;
  let workletNode: AudioWorkletNode | null = null;
  let workletUrl: string | null = null;
  let fallbackScriptNode: ScriptProcessorNode | null = null;

  const cleanup = () => {
    if (stopped) return;
    stopped = true;
    try {
      if (workletNode) {
        workletNode.port.onmessage = null;
        workletNode.disconnect();
      }
      if (fallbackScriptNode) {
        fallbackScriptNode.onaudioprocess = null;
        fallbackScriptNode.disconnect();
      }
      silentGain?.disconnect();
      source?.disconnect();
      if (workletUrl) {
        URL.revokeObjectURL(workletUrl);
        workletUrl = null;
      }
      stream.getTracks().forEach((track) => track.stop());
      audioCtx?.close().catch(() => {});
    } catch {
      // ignore cleanup error
    }
  };

  try {
    audioCtx = new AudioContextClass({ sampleRate: 48000 });
    if (audioCtx.state === 'suspended') {
      await audioCtx.resume();
    }
    source = audioCtx.createMediaStreamSource(stream);
    silentGain = audioCtx.createGain();
    silentGain.gain.value = 0;

    if (audioCtx.audioWorklet && typeof AudioWorkletNode !== 'undefined') {
      try {
        const blob = new Blob([PCM_CAPTURE_WORKLET_SOURCE], { type: 'application/javascript' });
        workletUrl = URL.createObjectURL(blob);
        await audioCtx.audioWorklet.addModule(workletUrl);
        workletNode = new AudioWorkletNode(audioCtx, 'mirage-pcm-capture', {
          numberOfInputs: 1,
          numberOfOutputs: 1,
          channelCount: 1,
        });
        workletNode.port.onmessage = (ev: MessageEvent<Float32Array>) => {
          if (!stopped && ev.data instanceof Float32Array) {
            chunks.push(ev.data);
          }
        };
        source.connect(workletNode);
        workletNode.connect(silentGain);
        silentGain.connect(audioCtx.destination);
      } catch {
        if (workletUrl) {
          URL.revokeObjectURL(workletUrl);
          workletUrl = null;
        }
        workletNode = null;
      }
    }

    if (!workletNode) {
      fallbackScriptNode = audioCtx.createScriptProcessor(4096, 1, 1);
      fallbackScriptNode.onaudioprocess = (e) => {
        if (stopped) return;
        const input = e.inputBuffer.getChannelData(0);
        chunks.push(new Float32Array(input));
        e.outputBuffer.getChannelData(0).fill(0);
      };
      source.connect(fallbackScriptNode);
      fallbackScriptNode.connect(silentGain);
      silentGain.connect(audioCtx.destination);
    }
  } catch (err) {
    cleanup();
    throw err;
  }

  const capturedSampleRate = audioCtx.sampleRate || 48000;

  const cancel = () => {
    cleanup();
    chunks.length = 0;
  };

  const stop = async (): Promise<RecordingResult> => {
    const durationMs = Math.max(Date.now() - startTime, 150);
    cleanup();

    let totalSamples = 0;
    for (const c of chunks) totalSamples += c.length;

    const fullSamples = new Float32Array(totalSamples);
    let offset = 0;
    let sumSq = 0;
    for (const c of chunks) {
      fullSamples.set(c, offset);
      for (let i = 0; i < c.length; i++) {
        sumSq += c[i] * c[i];
      }
      offset += c.length;
    }
    const rms = totalSamples > 0 ? Math.sqrt(sumSq / totalSamples) : 0;

    const wavBytes = encodeWavPCM16Mono(fullSamples, capturedSampleRate);

    // Chunked conversion avoids quadratic string concatenation on main thread
    const parts: string[] = [];
    const CHUNK = 0x4000;
    for (let i = 0; i < wavBytes.byteLength; i += CHUNK) {
      const slice = wavBytes.subarray(i, Math.min(i + CHUNK, wavBytes.byteLength));
      parts.push(String.fromCharCode(...slice));
    }
    const wavBase64 = btoa(parts.join(''));

    const blob = new Blob([wavBytes.buffer as ArrayBuffer], { type: 'audio/wav' });
    const blobUrl = URL.createObjectURL(blob);
    const durationSecs = Math.max(1, Math.round(durationMs / 1000));

    return {
      wavBase64,
      blobUrl,
      durationSecs,
      rms,
    };
  };

  const getDurationSecs = () => {
    return Math.floor((Date.now() - startTime) / 1000);
  };

  return {
    stop,
    cancel,
    getDurationSecs,
  };
}
