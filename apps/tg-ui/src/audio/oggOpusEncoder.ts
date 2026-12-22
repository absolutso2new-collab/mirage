/**
 * WebCodecs Opus + RFC 7845 OGG container muxer and Telegram 5-bit waveform encoder.
 * Encodes 48 kHz mono PCM into native `audio/ogg; codecs=opus` voice notes (`OggS`)
 * so Telegram clients render them as standard voice messages with real waveform bars.
 */

const OGG_CRC_TABLE: Uint32Array = (() => {
  const table = new Uint32Array(256);
  for (let i = 0; i < 256; i++) {
    let r = (i << 24) >>> 0;
    for (let j = 0; j < 8; j++) {
      r = (r & 0x80000000) !== 0 ? ((r << 1) ^ 0x04c11db7) >>> 0 : (r << 1) >>> 0;
    }
    table[i] = r >>> 0;
  }
  return table;
})();

function oggCrc32(page: Uint8Array): number {
  let crc = 0;
  for (let i = 0; i < page.length; i++) {
    crc = (((crc << 8) >>> 0) ^ OGG_CRC_TABLE[((crc >>> 24) ^ page[i]) & 0xff]) >>> 0;
  }
  return crc >>> 0;
}

export function uint8ArrayToBase64(bytes: Uint8Array): string {
  let bin = '';
  const chunkSize = 0x8000;
  for (let i = 0; i < bytes.length; i += chunkSize) {
    bin += String.fromCharCode(...bytes.subarray(i, i + chunkSize));
  }
  return btoa(bin);
}

export function decodeWavPcm16Mono(
  wavBytes: Uint8Array
): { samples: Float32Array; sampleRate: number } | null {
  if (wavBytes.length < 44) return null;
  const view = new DataView(wavBytes.buffer, wavBytes.byteOffset, wavBytes.byteLength);
  const riff =
    String.fromCharCode(wavBytes[0], wavBytes[1], wavBytes[2], wavBytes[3]) === 'RIFF';
  const wave =
    String.fromCharCode(wavBytes[8], wavBytes[9], wavBytes[10], wavBytes[11]) === 'WAVE';
  if (!riff || !wave) return null;

  let sampleRate = 48000;
  let channels = 1;
  let bitsPerSample = 16;
  let pos = 12;

  while (pos + 8 <= wavBytes.length) {
    const chunkId = String.fromCharCode(
      wavBytes[pos],
      wavBytes[pos + 1],
      wavBytes[pos + 2],
      wavBytes[pos + 3]
    );
    const chunkSize = view.getUint32(pos + 4, true);
    const dataStart = pos + 8;

    if (chunkId === 'fmt ' && dataStart + 16 <= wavBytes.length) {
      channels = view.getUint16(dataStart + 2, true) || 1;
      sampleRate = view.getUint32(dataStart + 4, true) || 48000;
      bitsPerSample = view.getUint16(dataStart + 14, true) || 16;
    } else if (chunkId === 'data') {
      if (bitsPerSample !== 16) return null;
      const dataEnd = Math.min(wavBytes.length, dataStart + chunkSize);
      const frameCount = Math.floor((dataEnd - dataStart) / (2 * channels));
      const samples = new Float32Array(frameCount);
      for (let i = 0; i < frameCount; i++) {
        let sum = 0;
        for (let c = 0; c < channels; c++) {
          sum += view.getInt16(dataStart + (i * channels + c) * 2, true) / 32768;
        }
        samples[i] = sum / channels;
      }
      return { samples, sampleRate };
    }

    const step = chunkSize + (chunkSize & 1);
    if (dataStart + step <= pos) break;
    pos = dataStart + step;
  }

  return null;
}

export function base64ToUint8Array(b64: string): Uint8Array {
  const clean = b64.includes('base64,') ? b64.split('base64,')[1] : b64;
  const bin = atob(clean.trim());
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) {
    out[i] = bin.charCodeAt(i);
  }
  return out;
}

/**
 * Computes Telegram 5-bit packed waveform (`0..=31` bars) from mono float samples.
 */
export function computeTelegramWaveform5Bit(
  samples: Float32Array,
  bars = 63
): { bars: number[]; packedBase64: string } {
  const safeBars = Math.max(1, bars);
  if (samples.length === 0) {
    const empty = new Array<number>(safeBars).fill(0);
    return { bars: empty, packedBase64: uint8ArrayToBase64(new Uint8Array(Math.ceil((safeBars * 5) / 8))) };
  }

  const peaks = new Float32Array(safeBars);
  const n = samples.length;
  for (let b = 0; b < safeBars; b++) {
    const start = Math.floor((b * n) / safeBars);
    const end = Math.min(n, Math.max(start + 1, Math.floor(((b + 1) * n) / safeBars)));
    let maxAbs = 0;
    for (let i = start; i < end; i++) {
      const a = Math.abs(samples[i]);
      if (a > maxAbs) maxAbs = a;
    }
    peaks[b] = maxAbs;
  }

  const sorted = Array.from(peaks).sort((a, b) => a - b);
  const p95 = sorted[Math.min(sorted.length - 1, Math.floor((sorted.length - 1) * 0.95))] || 0;
  const norm = Math.max(p95, 0.035);

  const barValues: number[] = new Array(safeBars);
  for (let b = 0; b < safeBars; b++) {
    barValues[b] = Math.min(31, Math.max(0, Math.round(Math.min(1, peaks[b] / norm) * 31)));
  }

  const packedBytes = new Uint8Array(Math.ceil((safeBars * 5) / 8));
  for (let i = 0; i < safeBars; i++) {
    const val = barValues[i] & 0x1f;
    const bitPos = i * 5;
    const byteIdx = Math.floor(bitPos / 8);
    const shift = bitPos % 8;
    const shifted = val << shift;
    packedBytes[byteIdx] |= shifted & 0xff;
    if (shift > 3 && byteIdx + 1 < packedBytes.length) {
      packedBytes[byteIdx + 1] |= (shifted >> 8) & 0xff;
    }
  }

  return {
    bars: barValues,
    packedBase64: uint8ArrayToBase64(packedBytes),
  };
}

function resampleLinear(samples: Float32Array, fromRate: number, toRate: number): Float32Array {
  if (fromRate === toRate || samples.length === 0) return samples;
  const ratio = fromRate / toRate;
  const outLen = Math.max(1, Math.round(samples.length / ratio));
  const out = new Float32Array(outLen);
  for (let i = 0; i < outLen; i++) {
    const pos = i * ratio;
    const idx = Math.floor(pos);
    const frac = pos - idx;
    const a = samples[Math.min(idx, samples.length - 1)];
    const b = samples[Math.min(idx + 1, samples.length - 1)];
    out[i] = a + (b - a) * frac;
  }
  return out;
}

function buildOggPage(
  packets: Uint8Array[],
  headerType: number,
  granulePos: bigint,
  serial: number,
  pageSeq: number
): Uint8Array {
  const lacingValues: number[] = [];
  let payloadLen = 0;
  for (const pkt of packets) {
    payloadLen += pkt.length;
    let rem = pkt.length;
    while (rem >= 255) {
      lacingValues.push(255);
      rem -= 255;
    }
    lacingValues.push(rem);
  }

  const headerLen = 27 + lacingValues.length;
  const page = new Uint8Array(headerLen + payloadLen);
  const view = new DataView(page.buffer);

  // "OggS"
  page[0] = 0x4f;
  page[1] = 0x67;
  page[2] = 0x67;
  page[3] = 0x53;
  page[4] = 0; // version
  page[5] = headerType;
  view.setBigInt64(6, granulePos, true);
  view.setUint32(14, serial >>> 0, true);
  view.setUint32(18, pageSeq >>> 0, true);
  view.setUint32(22, 0, true); // CRC placeholder
  page[26] = lacingValues.length;
  for (let i = 0; i < lacingValues.length; i++) {
    page[27 + i] = lacingValues[i];
  }

  let off = headerLen;
  for (const pkt of packets) {
    page.set(pkt, off);
    off += pkt.length;
  }

  const crc = oggCrc32(page);
  view.setUint32(22, crc, true);
  return page;
}

function createOpusHeadPacket(channels: number, preSkip: number, inputSampleRate: number): Uint8Array {
  const pkt = new Uint8Array(19);
  const view = new DataView(pkt.buffer);
  const magic = 'OpusHead';
  for (let i = 0; i < magic.length; i++) pkt[i] = magic.charCodeAt(i);
  pkt[8] = 1; // version
  pkt[9] = channels;
  view.setUint16(10, preSkip, true);
  view.setUint32(12, inputSampleRate, true);
  view.setInt16(16, 0, true); // output gain
  pkt[18] = 0; // channel mapping family 0
  return pkt;
}

function createOpusTagsPacket(vendor = 'Mirage'): Uint8Array {
  const vendorBytes = new TextEncoder().encode(vendor);
  const pkt = new Uint8Array(8 + 4 + vendorBytes.length + 4);
  const view = new DataView(pkt.buffer);
  const magic = 'OpusTags';
  for (let i = 0; i < magic.length; i++) pkt[i] = magic.charCodeAt(i);
  view.setUint32(8, vendorBytes.length, true);
  pkt.set(vendorBytes, 12);
  view.setUint32(12 + vendorBytes.length, 0, true); // user comment list length
  return pkt;
}

/**
 * Encodes mono PCM float samples into RFC 7845 OGG/Opus bytes via WebCodecs `AudioEncoder`.
 * Returns `null` if WebCodecs Opus encoding is unavailable in the runtime.
 */
export async function encodePcmToOggOpus(
  samples: Float32Array,
  sampleRate: number,
  bitrate = 32000
): Promise<Uint8Array | null> {
  if (typeof AudioEncoder === 'undefined' || typeof AudioData === 'undefined') {
    return null;
  }
  if (samples.length === 0) return null;

  try {
    const opusRate = 48000;
    const mono48 = resampleLinear(samples, sampleRate, opusRate);
    const config: AudioEncoderConfig = {
      codec: 'opus',
      sampleRate: opusRate,
      numberOfChannels: 1,
      bitrate,
      opus: {
        application: 'voip',
        frameDuration: 20000,
      },
    } as AudioEncoderConfig;

    const support = await AudioEncoder.isConfigSupported(config);
    if (!support.supported) {
      return null;
    }

    const packets: Uint8Array[] = [];
    let encoderError = false;
    const encoder = new AudioEncoder({
      output: (chunk) => {
        const buf = new Uint8Array(chunk.byteLength);
        chunk.copyTo(buf);
        if (buf.length > 0) {
          packets.push(buf);
        }
      },
      error: () => {
        encoderError = true;
      },
    });
    const frameSamples = 960; // 20 ms @ 48 kHz
    try {
      encoder.configure(config);

      const paddedTotal = Math.ceil(mono48.length / frameSamples) * frameSamples;
      const padded = new Float32Array(paddedTotal);
      padded.set(mono48);

      for (let offset = 0; offset < paddedTotal; offset += frameSamples) {
        const slice = padded.subarray(offset, offset + frameSamples);
        const timestampUs = Math.round((offset / opusRate) * 1_000_000);
        const audioData = new AudioData({
          format: 'f32-planar',
          sampleRate: opusRate,
          numberOfFrames: frameSamples,
          numberOfChannels: 1,
          timestamp: timestampUs,
          data: slice,
        });
        try {
          encoder.encode(audioData);
        } finally {
          audioData.close();
        }
      }

      await encoder.flush();
    } finally {
      try {
        encoder.close();
      } catch {
        // already closed
      }
    }

    if (encoderError || packets.length === 0) {
      return null;
    }

    const preSkip = 312;
    const serial = (Math.floor(Math.random() * 0x7fffffff) ^ Date.now()) >>> 0;
    const pages: Uint8Array[] = [];
    let pageSeq = 0;

    pages.push(buildOggPage([createOpusHeadPacket(1, preSkip, opusRate)], 0x02, 0n, serial, pageSeq++));
    pages.push(buildOggPage([createOpusTagsPacket('Mirage')], 0x00, 0n, serial, pageSeq++));

    const maxPacketsPerPage = 20;
    let granule = BigInt(preSkip);
    const totalGranule = BigInt(preSkip + mono48.length);

    for (let i = 0; i < packets.length; i += maxPacketsPerPage) {
      const batch = packets.slice(i, i + maxPacketsPerPage);
      const isLast = i + maxPacketsPerPage >= packets.length;
      granule += BigInt(batch.length * frameSamples);
      const pageGranule = isLast ? (totalGranule > granule ? granule : totalGranule) : granule;
      pages.push(buildOggPage(batch, isLast ? 0x04 : 0x00, pageGranule, serial, pageSeq++));
    }

    let totalLen = 0;
    for (const p of pages) totalLen += p.length;
    const oggBytes = new Uint8Array(totalLen);
    let cursor = 0;
    for (const p of pages) {
      oggBytes.set(p, cursor);
      cursor += p.length;
    }
    return oggBytes;
  } catch {
    return null;
  }
}
