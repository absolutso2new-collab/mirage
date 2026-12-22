/**
 * Real WebRTC + MediaStream engine for Mirage 1-on-1 Telegram Voice & Video Calls.
 *
 * - Captures microphone (`getUserMedia`) & runs real-time 48 kHz Xiph RNNoise WASM via AudioWorklet
 * - Configures `RTCPeerConnection` with Telegram's MTProto `PhoneConnectionWebrtc` STUN/TURN servers
 * - Implements official `tgcalls` v2 (`InstanceV2Impl` 7.0.0/8.0.0/9.0.0) unidirectional channel protocol:
 *   each peer offers its own `sendonly` channels (`NegotiateChannels`) and answers the peer's `NegotiateChannels`
 *   offer, strips `sdes:mid`/`rtp-stream-id` extensions, pins DTLS `setup` (caller=client, callee=server),
 *   and opens the SCTP `"data"` channel (`port 5000`) for `MediaState` & in-band signaling.
 * - Supports live RNNoise level switching, mic/cam device switching, automatic ICE restart, and RTP/RTT stats.
 */

import { RnnoiseCallPipeline } from '../audio/rnnoisePipeline';
import { CallConnectionInfo, NoiseSuppressionLevel } from '../types/mirage';

export interface CallMediaDeviceOption {
  deviceId: string;
  label: string;
  kind: 'audioinput' | 'videoinput' | 'audiooutput';
}

export interface CallEngineCallbacks {
  onLocalStream: (stream: MediaStream | null) => void;
  onRemoteStream: (stream: MediaStream | null) => void;
  onRemoteVideoActive: (active: boolean) => void;
  onAudioLevel?: (level: number) => void;
  onMediaStatus: (label: string) => void;
  onSendSignaling: (payloadBase64: string) => void;
  onDiagLog?: (line: string) => void;
}

interface TgDtlsFingerprint {
  hash: string;
  setup: string;
  fingerprint: string;
}

interface TgRtpExtension {
  id: number;
  uri: string;
}

interface TgFeedbackType {
  type: string;
  subtype: string;
}

interface TgPayloadType {
  id: number;
  name: string;
  clockrate: number;
  channels: number;
  feedbackTypes: TgFeedbackType[];
  parameters: Record<string, string>;
}

interface TgSsrcGroup {
  semantics: string;
  ssrcs: string[];
}

interface TgMediaContent {
  type: 'audio' | 'video';
  ssrc: string;
  ssrcGroups?: TgSsrcGroup[];
  payloadTypes: TgPayloadType[];
  rtpExtensions: TgRtpExtension[];
}

interface ParsedLocalSection {
  kind: 'audio' | 'video' | 'application';
  mid: string;
  direction: 'sendonly' | 'recvonly' | 'sendrecv' | 'inactive';
  portZero: boolean;
  content: TgMediaContent | null;
}

interface ParsedLocalSdp {
  ufrag: string;
  pwd: string;
  fingerprints: TgDtlsFingerprint[];
  sections: ParsedLocalSection[];
}

// Official tgcalls v2 rule: sdes:mid & RID extensions must be stripped because mids are local to each side
const STRIPPED_RTP_EXT_URIS = new Set([
  'urn:ietf:params:rtp-hdrext:sdes:mid',
  'urn:ietf:params:rtp-hdrext:sdes:rtp-stream-id',
  'urn:ietf:params:rtp-hdrext:sdes:repaired-rtp-stream-id',
]);

function normalizeNoiseLevel(val: boolean | NoiseSuppressionLevel | undefined): NoiseSuppressionLevel {
  if (val === 'off' || val === 'soft' || val === 'max') return val;
  if (typeof val === 'boolean') return val ? 'soft' : 'off';
  const low = String(val ?? '').toLowerCase();
  if (low === 'off' || low === 'soft' || low === 'max') return low;
  return 'soft';
}

function encodeJsonBase64(obj: unknown): string {
  const json = JSON.stringify(obj);
  const bytes = new TextEncoder().encode(json);
  let binary = '';
  for (let i = 0; i < bytes.length; i++) {
    binary += String.fromCharCode(bytes[i]);
  }
  return btoa(binary);
}

function decodeJsonBase64(b64: string): Record<string, unknown> | null {
  try {
    const binary = atob(b64);
    const bytes = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i++) {
      bytes[i] = binary.charCodeAt(i);
    }
    const text = new TextDecoder().decode(bytes);
    const firstJsonIdx = text.indexOf('{');
    const cleanText = firstJsonIdx > 0 ? text.slice(firstJsonIdx) : text;
    const parsed = JSON.parse(cleanText);
    return parsed && typeof parsed === 'object' ? (parsed as Record<string, unknown>) : null;
  } catch (err) {
    console.warn('[MirageCall] Failed to decode signaling JSON:', err);
    return null;
  }
}

function decodeDataChannelPayload(raw: string): Record<string, unknown> | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  if (trimmed.startsWith('{')) {
    try {
      const parsed = JSON.parse(trimmed);
      return parsed && typeof parsed === 'object' ? (parsed as Record<string, unknown>) : null;
    } catch {
      return null;
    }
  }
  return decodeJsonBase64(trimmed);
}

function parseFmtpParams(raw: string): Record<string, string> {
  const out: Record<string, string> = {};
  for (const part of raw.split(';')) {
    const trimmed = part.trim();
    if (!trimmed) continue;
    const eq = trimmed.indexOf('=');
    if (eq > 0) {
      out[trimmed.slice(0, eq).trim()] = trimmed.slice(eq + 1).trim();
    } else {
      out[trimmed] = '';
    }
  }
  return out;
}

function parseLocalSdpForTgcalls(sdp: string, setupOverride?: string): ParsedLocalSdp {
  const rawLines = sdp.split(/\r?\n/);
  let globalUfrag = '';
  let globalPwd = '';
  const globalFingerprints: TgDtlsFingerprint[] = [];
  let globalSetup = setupOverride || 'actpass';

  const mediaBlocks: Array<{ kind: 'audio' | 'video' | 'application'; portZero: boolean; lines: string[] }> = [];
  let currentBlock: { kind: 'audio' | 'video' | 'application'; portZero: boolean; lines: string[] } | null = null;

  for (const line of rawLines) {
    if (line.startsWith('m=')) {
      const mMatch = line.match(/^m=(\S+)\s+(\d+)/);
      const mKind = mMatch?.[1];
      const portZero = mMatch ? mMatch[2] === '0' : false;
      if (mKind === 'audio' || mKind === 'video' || mKind === 'application') {
        currentBlock = { kind: mKind, portZero, lines: [line] };
        mediaBlocks.push(currentBlock);
      } else {
        currentBlock = null;
      }
      continue;
    }
    if (currentBlock) {
      currentBlock.lines.push(line);
    } else {
      if (line.startsWith('a=ice-ufrag:')) globalUfrag = line.slice(12).trim();
      else if (line.startsWith('a=ice-pwd:')) globalPwd = line.slice(10).trim();
      else if (line.startsWith('a=setup:') && !setupOverride) globalSetup = line.slice(8).trim();
      else if (line.startsWith('a=fingerprint:')) {
        const rest = line.slice(14).trim().split(/\s+/);
        if (rest.length >= 2) {
          globalFingerprints.push({
            hash: rest[0].toLowerCase(),
            fingerprint: rest[1],
            setup: globalSetup,
          });
        }
      }
    }
  }

  let ufrag = globalUfrag;
  let pwd = globalPwd;
  const fingerprints: TgDtlsFingerprint[] = [...globalFingerprints];
  const sections: ParsedLocalSection[] = [];

  for (const block of mediaBlocks) {
    let mid = String(sections.length);
    let blockSetup = setupOverride || globalSetup;
    let direction: ParsedLocalSection['direction'] = block.portZero ? 'inactive' : 'sendrecv';
    const blockFps: Array<{ hash: string; fingerprint: string }> = [];
    let primarySsrc = '';
    const ssrcGroups: TgSsrcGroup[] = [];
    const rtpExtensions: TgRtpExtension[] = [];
    const payloadMap = new Map<number, TgPayloadType>();
    const payloadOrder: number[] = [];

    for (const line of block.lines) {
      if (line.startsWith('a=mid:')) {
        mid = line.slice(6).trim();
      } else if (line.startsWith('a=ice-ufrag:') && !ufrag) {
        ufrag = line.slice(12).trim();
      } else if (line.startsWith('a=ice-pwd:') && !pwd) {
        pwd = line.slice(10).trim();
      } else if (line.startsWith('a=setup:') && !setupOverride) {
        blockSetup = line.slice(8).trim();
      } else if (line === 'a=sendonly' || line === 'a=recvonly' || line === 'a=sendrecv' || line === 'a=inactive') {
        direction = line.slice(2) as ParsedLocalSection['direction'];
      } else if (line.startsWith('a=fingerprint:')) {
        const rest = line.slice(14).trim().split(/\s+/);
        if (rest.length >= 2) {
          blockFps.push({ hash: rest[0].toLowerCase(), fingerprint: rest[1] });
        }
      } else if (line.startsWith('a=extmap:')) {
        const m = line.match(/^a=extmap:(\d+)(?:\/\S+)?\s+(\S+)/);
        if (m && !STRIPPED_RTP_EXT_URIS.has(m[2])) {
          rtpExtensions.push({ id: Number(m[1]), uri: m[2] });
        }
      } else if (line.startsWith('a=rtpmap:')) {
        const m = line.match(/^a=rtpmap:(\d+)\s+([^/\s]+)\/(\d+)(?:\/(\d+))?/);
        if (m) {
          const id = Number(m[1]);
          const name = m[2];
          const clockrate = Number(m[3]);
          const channels = m[4] ? Number(m[4]) : block.kind === 'audio' ? 1 : 0;
          if (!payloadMap.has(id)) {
            payloadOrder.push(id);
            payloadMap.set(id, {
              id,
              name,
              clockrate,
              channels,
              feedbackTypes: [],
              parameters: {},
            });
          }
        }
      } else if (line.startsWith('a=fmtp:')) {
        const m = line.match(/^a=fmtp:(\d+)\s+(.+)$/);
        if (m) {
          const pt = payloadMap.get(Number(m[1]));
          if (pt) {
            pt.parameters = parseFmtpParams(m[2]);
          }
        }
      } else if (line.startsWith('a=rtcp-fb:')) {
        const m = line.match(/^a=rtcp-fb:(\d+)\s+(\S+)(?:\s+(\S+))?/);
        if (m) {
          const pt = payloadMap.get(Number(m[1]));
          if (pt) {
            pt.feedbackTypes.push({ type: m[2], subtype: m[3] ?? '' });
          }
        }
      } else if (line.startsWith('a=ssrc-group:')) {
        const parts = line.slice(13).trim().split(/\s+/);
        if (parts.length >= 2) {
          ssrcGroups.push({ semantics: parts[0], ssrcs: parts.slice(1) });
        }
      } else if (line.startsWith('a=ssrc:') && !primarySsrc) {
        const m = line.match(/^a=ssrc:(\d+)\b/);
        if (m) {
          primarySsrc = m[1];
        }
      }
    }

    if (fingerprints.length === 0 && blockFps.length > 0) {
      for (const fp of blockFps) {
        fingerprints.push({ hash: fp.hash, fingerprint: fp.fingerprint, setup: blockSetup });
      }
    }

    const payloadTypes = payloadOrder
      .map((id) => payloadMap.get(id))
      .filter((pt): pt is TgPayloadType => Boolean(pt));

    const content: TgMediaContent | null =
      block.kind !== 'application' && payloadTypes.length > 0
        ? {
            type: block.kind,
            ssrc: primarySsrc,
            ...(ssrcGroups.length > 0 ? { ssrcGroups } : {}),
            payloadTypes,
            rtpExtensions,
          }
        : null;

    sections.push({
      kind: block.kind,
      mid,
      direction,
      portZero: block.portZero,
      content,
    });
  }

  return { ufrag, pwd, fingerprints, sections };
}

function parseRemoteTgMediaContents(rawContents: unknown): TgMediaContent[] {
  if (!Array.isArray(rawContents)) return [];
  const out: TgMediaContent[] = [];
  for (const item of rawContents) {
    if (!item || typeof item !== 'object') continue;
    const obj = item as Record<string, unknown>;
    const rawType = String(obj['type'] ?? obj['@type'] ?? '').toLowerCase();
    const kind: 'audio' | 'video' | null =
      rawType === 'audio' ? 'audio' : rawType === 'video' ? 'video' : null;
    if (!kind) continue;

    const ssrcVal = obj['ssrc'];
    const ssrc =
      typeof ssrcVal === 'string'
        ? ssrcVal
        : typeof ssrcVal === 'number'
          ? String(Math.trunc(ssrcVal))
          : '';

    const ssrcGroups: TgSsrcGroup[] = [];
    if (Array.isArray(obj['ssrcGroups'])) {
      for (const g of obj['ssrcGroups']) {
        if (!g || typeof g !== 'object') continue;
        const gObj = g as Record<string, unknown>;
        const semantics = typeof gObj['semantics'] === 'string' ? gObj['semantics'] : '';
        const ssrcs = Array.isArray(gObj['ssrcs'])
          ? gObj['ssrcs'].map((s) => String(s)).filter(Boolean)
          : [];
        if (semantics && ssrcs.length > 0) {
          ssrcGroups.push({ semantics, ssrcs });
        }
      }
    }

    const payloadTypes: TgPayloadType[] = [];
    if (Array.isArray(obj['payloadTypes'])) {
      for (const ptRaw of obj['payloadTypes']) {
        if (!ptRaw || typeof ptRaw !== 'object') continue;
        const p = ptRaw as Record<string, unknown>;
        const id = Number(p['id']);
        const name = typeof p['name'] === 'string' ? p['name'] : '';
        const clockrate = Number(p['clockrate']) || (kind === 'audio' ? 48000 : 90000);
        const channels = Number(p['channels']) || (kind === 'audio' ? 1 : 0);
        if (!Number.isFinite(id) || !name) continue;
        const feedbackTypes: TgFeedbackType[] = [];
        if (Array.isArray(p['feedbackTypes'])) {
          for (const fb of p['feedbackTypes']) {
            if (!fb || typeof fb !== 'object') continue;
            const fbObj = fb as Record<string, unknown>;
            if (typeof fbObj['type'] === 'string') {
              feedbackTypes.push({
                type: fbObj['type'],
                subtype: typeof fbObj['subtype'] === 'string' ? fbObj['subtype'] : '',
              });
            }
          }
        }
        const parameters: Record<string, string> = {};
        if (p['parameters'] && typeof p['parameters'] === 'object' && !Array.isArray(p['parameters'])) {
          for (const [k, v] of Object.entries(p['parameters'] as Record<string, unknown>)) {
            parameters[k] = v === null || v === undefined ? '' : String(v);
          }
        }
        payloadTypes.push({ id, name, clockrate, channels, feedbackTypes, parameters });
      }
    }

    const rtpExtensions: TgRtpExtension[] = [];
    if (Array.isArray(obj['rtpExtensions'])) {
      for (const ext of obj['rtpExtensions']) {
        if (!ext || typeof ext !== 'object') continue;
        const eObj = ext as Record<string, unknown>;
        const id = Number(eObj['id']);
        const uri = typeof eObj['uri'] === 'string' ? eObj['uri'] : '';
        if (Number.isFinite(id) && uri && !STRIPPED_RTP_EXT_URIS.has(uri)) {
          rtpExtensions.push({ id, uri });
        }
      }
    }

    out.push({
      type: kind,
      ssrc,
      ...(ssrcGroups.length > 0 ? { ssrcGroups } : {}),
      payloadTypes,
      rtpExtensions,
    });
  }
  return out;
}

function renderApplicationSectionLines(
  mid: string,
  ufrag: string,
  pwd: string,
  fp: TgDtlsFingerprint,
  setup: string,
  rejected = false
): string[] {
  if (rejected) {
    return [
      'm=application 0 UDP/DTLS/SCTP webrtc-datachannel',
      'c=IN IP4 0.0.0.0',
      `a=ice-ufrag:${ufrag}`,
      `a=ice-pwd:${pwd}`,
      `a=fingerprint:${fp.hash} ${fp.fingerprint}`,
      `a=setup:${setup}`,
      `a=mid:${mid}`,
    ];
  }
  return [
    'm=application 9 UDP/DTLS/SCTP webrtc-datachannel',
    'c=IN IP4 0.0.0.0',
    `a=ice-ufrag:${ufrag}`,
    `a=ice-pwd:${pwd}`,
    'a=ice-options:trickle',
    `a=fingerprint:${fp.hash} ${fp.fingerprint}`,
    `a=setup:${setup}`,
    `a=mid:${mid}`,
    'a=sctp-port:5000',
    'a=max-message-size:262144',
  ];
}

function renderMediaSectionLines(
  kind: 'audio' | 'video',
  mid: string,
  content: TgMediaContent | null,
  ufrag: string,
  pwd: string,
  fp: TgDtlsFingerprint,
  setup: string,
  direction: 'sendonly' | 'recvonly' | 'sendrecv' | 'inactive' = 'sendrecv',
  includeSsrc = true
): string[] {
  if (!content || content.payloadTypes.length === 0 || direction === 'inactive') {
    const ptStr =
      content && content.payloadTypes.length > 0
        ? content.payloadTypes.map((p) => p.id).join(' ')
        : kind === 'audio'
          ? '111'
          : '96';
    return [
      `m=${kind} 0 UDP/TLS/RTP/SAVPF ${ptStr}`,
      'c=IN IP4 0.0.0.0',
      `a=ice-ufrag:${ufrag}`,
      `a=ice-pwd:${pwd}`,
      `a=fingerprint:${fp.hash} ${fp.fingerprint}`,
      `a=setup:${setup}`,
      `a=mid:${mid}`,
      'a=inactive',
    ];
  }

  const ptIds = content.payloadTypes.map((p) => p.id).join(' ');
  const lines: string[] = [
    `m=${kind} 9 UDP/TLS/RTP/SAVPF ${ptIds}`,
    'c=IN IP4 0.0.0.0',
    'a=rtcp:9 IN IP4 0.0.0.0',
    `a=ice-ufrag:${ufrag}`,
    `a=ice-pwd:${pwd}`,
    'a=ice-options:trickle',
    `a=fingerprint:${fp.hash} ${fp.fingerprint}`,
    `a=setup:${setup}`,
    `a=mid:${mid}`,
    `a=${direction}`,
    'a=rtcp-mux',
  ];
  if (kind === 'video') {
    lines.push('a=rtcp-rsize');
  }

  for (const ext of content.rtpExtensions) {
    if (!STRIPPED_RTP_EXT_URIS.has(ext.uri)) {
      lines.push(`a=extmap:${ext.id} ${ext.uri}`);
    }
  }

  for (const pt of content.payloadTypes) {
    const chSuffix = kind === 'audio' && pt.channels > 1 ? `/${pt.channels}` : '';
    lines.push(`a=rtpmap:${pt.id} ${pt.name}/${pt.clockrate}${chSuffix}`);
    for (const fb of pt.feedbackTypes) {
      lines.push(fb.subtype ? `a=rtcp-fb:${pt.id} ${fb.type} ${fb.subtype}` : `a=rtcp-fb:${pt.id} ${fb.type}`);
    }
    const paramEntries = Object.entries(pt.parameters);
    if (paramEntries.length > 0) {
      const fmtpStr = paramEntries
        .map(([k, v]) => (v === '' ? k : `${k}=${v}`))
        .join(';');
      lines.push(`a=fmtp:${pt.id} ${fmtpStr}`);
    }
  }

  if (includeSsrc) {
    const allSsrcs = new Set<string>();
    if (content.ssrc && content.ssrc !== '0') {
      allSsrcs.add(content.ssrc);
    }
    if (content.ssrcGroups) {
      for (const grp of content.ssrcGroups) {
        if (grp.ssrcs.length > 0) {
          lines.push(`a=ssrc-group:${grp.semantics} ${grp.ssrcs.join(' ')}`);
          for (const s of grp.ssrcs) {
            if (s && s !== '0') allSsrcs.add(s);
          }
        }
      }
    }
    for (const ssrc of allSsrcs) {
      lines.push(`a=ssrc:${ssrc} cname:tgcalls`);
      lines.push(`a=ssrc:${ssrc} msid:tgcalls ${mid}`);
    }
  }

  return lines;
}

interface RemoteChannelEntry {
  ssrc: string;
  mid: string;
  content: TgMediaContent;
  active: boolean;
}

function synthesizeRemoteSdpFromTgcalls(
  remoteSetup: { ufrag: string; pwd: string; fingerprints: TgDtlsFingerprint[] },
  remoteChannels: Map<string, RemoteChannelEntry>,
  sdpType: 'offer' | 'answer',
  isOutgoing: boolean,
  localSections: ParsedLocalSection[],
  localAcceptedBySsrc: Map<string, TgMediaContent>,
  answerTargetContents?: TgMediaContent[]
): string | null {
  if (!remoteSetup.ufrag || !remoteSetup.pwd || remoteSetup.fingerprints.length === 0) {
    return null;
  }
  const fp = remoteSetup.fingerprints[0];
  if (!fp?.fingerprint) return null;

  // tgcalls DTLS role rule:
  // Caller is ALWAYS DTLS client -> remote setup is 'passive'.
  // Callee is ALWAYS DTLS server -> remote setup is 'active'.
  const setup = isOutgoing ? 'passive' : 'active';

  const remoteByMid = new Map<string, RemoteChannelEntry>();
  for (const ch of remoteChannels.values()) {
    remoteByMid.set(ch.mid, ch);
  }

  const sectionBlocks: Array<{ mid: string; active: boolean; lines: string[] }> = [];
  const coveredRemoteMids = new Set<string>();
  let hasApplicationSection = false;

  for (const sec of localSections) {
    if (sec.kind === 'application') {
      hasApplicationSection = true;
      sectionBlocks.push({
        mid: sec.mid,
        active: !sec.portZero,
        lines: renderApplicationSectionLines(sec.mid, remoteSetup.ufrag, remoteSetup.pwd, fp, setup, sec.portZero),
      });
      continue;
    }

    const remoteEntry = remoteByMid.get(sec.mid);
    if (remoteEntry) {
      coveredRemoteMids.add(remoteEntry.mid);
      const active = remoteEntry.active && !sec.portZero;
      sectionBlocks.push({
        mid: sec.mid,
        active,
        lines: renderMediaSectionLines(
          sec.kind,
          sec.mid,
          remoteEntry.content,
          remoteSetup.ufrag,
          remoteSetup.pwd,
          fp,
          setup,
          active ? 'sendonly' : 'inactive',
          active
        ),
      });
      continue;
    }

    // Local outgoing sendonly section -> peer's corresponding remote section is recvonly (with NO a=ssrc!)
    const ssrc = sec.content?.ssrc || '';
    let acceptedContent: TgMediaContent | null = null;
    if (sdpType === 'answer' && answerTargetContents && ssrc) {
      acceptedContent = answerTargetContents.find((c) => c.ssrc === ssrc) ?? null;
    }
    if (!acceptedContent && ssrc) {
      acceptedContent = localAcceptedBySsrc.get(ssrc) ?? null;
    }
    if (!acceptedContent) {
      acceptedContent = sec.content;
    }

    const isSending = !sec.portZero && (sec.direction === 'sendonly' || sec.direction === 'sendrecv') && Boolean(acceptedContent);
    sectionBlocks.push({
      mid: sec.mid,
      active: isSending,
      lines: renderMediaSectionLines(
        sec.kind,
        sec.mid,
        acceptedContent,
        remoteSetup.ufrag,
        remoteSetup.pwd,
        fp,
        setup,
        isSending ? 'recvonly' : 'inactive',
        false
      ),
    });
  }

  // On a remote OFFER, append any newly announced active remote channels + SCTP data channel if missing
  if (sdpType === 'offer') {
    for (const ch of remoteChannels.values()) {
      if (!ch.active || coveredRemoteMids.has(ch.mid)) continue;
      sectionBlocks.push({
        mid: ch.mid,
        active: true,
        lines: renderMediaSectionLines(
          ch.content.type,
          ch.mid,
          ch.content,
          remoteSetup.ufrag,
          remoteSetup.pwd,
          fp,
          setup,
          'sendonly',
          true
        ),
      });
    }
    if (!hasApplicationSection) {
      sectionBlocks.push({
        mid: 'd',
        active: true,
        lines: renderApplicationSectionLines('d', remoteSetup.ufrag, remoteSetup.pwd, fp, setup, false),
      });
    }
  }

  if (sectionBlocks.length === 0) {
    return null;
  }

  const activeMids = sectionBlocks.filter((b) => b.active).map((b) => b.mid);
  const lines: string[] = [
    'v=0',
    `o=- ${Date.now()} 2 IN IP4 127.0.0.1`,
    's=-',
    't=0 0',
    ...(activeMids.length > 0 ? [`a=group:BUNDLE ${activeMids.join(' ')}`] : []),
    'a=msid-semantic: WMS tgcalls',
  ];
  for (const blk of sectionBlocks) {
    lines.push(...blk.lines);
  }
  lines.push('');
  return lines.join('\r\n');
}

export function buildIceServersFromTelegram(connections: CallConnectionInfo[]): RTCIceServer[] {
  const servers: RTCIceServer[] = [];
  for (const c of connections) {
    if (!c.is_webrtc && !c.stun && !c.turn) continue;
    const host = c.ip || (c.ipv6 ? `[${c.ipv6}]` : '');
    if (!host || !c.port) continue;
    if (c.stun) {
      servers.push({ urls: `stun:${host}:${c.port}` });
    }
    if (c.turn && c.username && c.password) {
      servers.push({
        urls: [`turn:${host}:${c.port}?transport=udp`, `turn:${host}:${c.port}?transport=tcp`],
        username: c.username,
        credential: c.password,
      });
    }
  }
  servers.push({ urls: 'stun:stun.l.google.com:19302' });
  return servers;
}

export async function listCallMediaDevices(): Promise<CallMediaDeviceOption[]> {
  if (!navigator.mediaDevices?.enumerateDevices) return [];
  try {
    const raw = await navigator.mediaDevices.enumerateDevices();
    return raw
      .filter(
        (d): d is MediaDeviceInfo & { kind: 'audioinput' | 'videoinput' | 'audiooutput' } =>
          d.kind === 'audioinput' || d.kind === 'videoinput' || d.kind === 'audiooutput'
      )
      .map((d, idx) => ({
        deviceId: d.deviceId || `default_${idx}`,
        kind: d.kind,
        label:
          d.label ||
          (d.kind === 'audioinput'
            ? `Микрофон ${idx + 1}`
            : d.kind === 'videoinput'
              ? `Камера ${idx + 1}`
              : `Динамики ${idx + 1}`),
      }));
  } catch {
    return [];
  }
}

export class WebRtcCallEngine {
  private pc: RTCPeerConnection | null = null;
  private dataChannel: RTCDataChannel | null = null;
  private localStream: MediaStream | null = null;
  private remoteStream: MediaStream | null = null;
  private cameraTrack: MediaStreamTrack | null = null;
  private screenTrack: MediaStreamTrack | null = null;
  private rawAudioTrack: MediaStreamTrack | null = null;
  private audioTrack: MediaStreamTrack | null = null;
  private rnnoisePipeline: RnnoiseCallPipeline | null = null;
  private videoTransceiver: RTCRtpTransceiver | null = null;
  private audioSender: RTCRtpSender | null = null;
  private videoSender: RTCRtpSender | null = null;
  private audioCtx: AudioContext | null = null;
  private levelTimer: number | null = null;
  private statsTimer: number | null = null;
  private statsTicks = 0;
  private disconnectRecoveryTimer: number | null = null;
  private toneTimer: number | null = null;
  private isOutgoing = true;
  private isMuted = false;
  private rnnoiseLevel: NoiseSuppressionLevel = 'soft';
  private preferredMicId: string | null = null;
  private preferredCamId: string | null = null;
  private destroyed = false;
  private pendingIce: RTCIceCandidateInit[] = [];
  private pendingSignals: string[] = [];
  private remoteSetup: { ufrag: string; pwd: string; fingerprints: TgDtlsFingerprint[] } | null = null;

  // tgcalls v2 unidirectional channel negotiation state
  private pendingLocalOfferExchangeId: string | null = null;
  private supersededOfferExchangeIds = new Set<string>();
  private localAcceptedBySsrc = new Map<string, TgMediaContent>();
  private remoteChannels = new Map<string, RemoteChannelEntry>();
  private remoteNegotiateQueue: Array<{
    exchangeId: string;
    contents: TgMediaContent[];
    isAnswer: boolean;
  }> = [];
  private sdpBusy = false;
  private localInitialOfferSent = false;
  private pendingRenegotiate = false;
  private lastSentIceKey = '';
  private localPrimaryMid = '0';
  private prepareMediaPromise: Promise<MediaStream | null> | null = null;
  private meterSource: MediaStreamAudioSourceNode | null = null;
  private meterAnalyser: AnalyserNode | null = null;
  private audioLevelListener: ((level: number) => void) | null = null;
  private meterActive = true;
  private lastMediaStatus = '';
  private statsInFlight = false;
  private lastIceRestartMs = 0;

  private callbacks: CallEngineCallbacks;

  constructor(callbacks: CallEngineCallbacks) {
    this.callbacks = callbacks;
  }

  setAudioLevelListener(fn: ((level: number) => void) | null): void {
    this.audioLevelListener = fn;
    if (fn && this.isMuted) {
      fn(0);
    }
  }

  setMeterActive(active: boolean): void {
    this.meterActive = active;
    if (!active) {
      this.audioLevelListener?.(0);
      this.callbacks.onAudioLevel?.(0);
    }
  }

  private emitMediaStatus(label: string): void {
    if (this.destroyed || label === this.lastMediaStatus) return;
    this.lastMediaStatus = label;
    this.callbacks.onMediaStatus(label);
  }

  startTone(kind: 'dial' | 'ring', volume = 0.8): void {
    this.stopTone();
    const clampedVol = Math.min(1, Math.max(0, volume));
    if (clampedVol <= 0.005) return;
    try {
      if (this.audioCtx && this.audioCtx.state !== 'closed') {
        void this.audioCtx.close().catch(() => {});
      }
      const ctx = new AudioContext();
      this.audioCtx = ctx;
      void ctx.resume().catch(() => {});
      const playPulse = () => {
        if (this.destroyed || ctx.state === 'closed') return;
        const now = ctx.currentTime;
        if (kind === 'dial') {
          const osc1 = ctx.createOscillator();
          const osc2 = ctx.createOscillator();
          const gain = ctx.createGain();
          osc1.type = 'sine';
          osc2.type = 'sine';
          osc1.frequency.setValueAtTime(425, now);
          osc2.frequency.setValueAtTime(440, now);
          gain.gain.setValueAtTime(0.0001, now);
          gain.gain.exponentialRampToValueAtTime(Math.max(0.01, 0.05 * clampedVol), now + 0.05);
          gain.gain.exponentialRampToValueAtTime(0.0001, now + 0.85);
          osc1.connect(gain);
          osc2.connect(gain);
          gain.connect(ctx.destination);
          osc1.start(now);
          osc2.start(now);
          osc1.stop(now + 0.9);
          osc2.stop(now + 0.9);
        } else {
          // Clear two-burst incoming ringtone chime
          const peak = Math.max(0.02, 0.16 * clampedVol);
          const bursts = [
            { offset: 0, f1: 587.33, f2: 880, dur: 0.28 },
            { offset: 0.34, f1: 659.25, f2: 987.77, dur: 0.34 },
          ];
          for (const b of bursts) {
            const osc1 = ctx.createOscillator();
            const osc2 = ctx.createOscillator();
            const gain = ctx.createGain();
            osc1.type = 'sine';
            osc2.type = 'triangle';
            osc1.frequency.setValueAtTime(b.f1, now + b.offset);
            osc2.frequency.setValueAtTime(b.f2, now + b.offset);
            gain.gain.setValueAtTime(0.0001, now + b.offset);
            gain.gain.exponentialRampToValueAtTime(peak, now + b.offset + 0.03);
            gain.gain.exponentialRampToValueAtTime(0.0001, now + b.offset + b.dur);
            osc1.connect(gain);
            osc2.connect(gain);
            gain.connect(ctx.destination);
            osc1.start(now + b.offset);
            osc2.start(now + b.offset);
            osc1.stop(now + b.offset + b.dur + 0.03);
            osc2.stop(now + b.offset + b.dur + 0.03);
          }
        }
      };
      playPulse();
      this.toneTimer = window.setInterval(playPulse, kind === 'dial' ? 2800 : 1650);
    } catch {
      // Autoplay or audio device unavailable — fail gracefully
    }
  }

  stopTone(): void {
    if (this.toneTimer !== null) {
      window.clearInterval(this.toneTimer);
      this.toneTimer = null;
    }
    if (this.audioCtx && !this.meterSource) {
      void this.audioCtx.close().catch(() => {});
      this.audioCtx = null;
    }
  }

  private async setupProcessedAudioTrack(rawTrack: MediaStreamTrack): Promise<MediaStreamTrack> {
    this.rnnoisePipeline?.destroy();
    this.rnnoisePipeline = null;
    this.rawAudioTrack = rawTrack;

    const rawOnlyStream = new MediaStream([rawTrack]);
    const pipeline = await RnnoiseCallPipeline.create(
      rawOnlyStream,
      this.rnnoiseLevel,
      this.callbacks.onDiagLog
    );
    if (this.destroyed) {
      pipeline?.destroy();
      return rawTrack;
    }

    if (pipeline) {
      this.rnnoisePipeline = pipeline;
      pipeline.outputTrack.enabled = !this.isMuted;
      this.startAnalyserMeter(pipeline.analyser);
      this.callbacks.onDiagLog?.(`RNNoise AudioWorklet ready (level=${this.rnnoiseLevel})`);
      return pipeline.outputTrack;
    }

    // Fallback to Chromium built-in NS + AGC if AudioWorklet/WASM unavailable
    void rawTrack
      .applyConstraints({
        echoCancellation: true,
        noiseSuppression: this.rnnoiseLevel !== 'off',
        autoGainControl: true,
      })
      .catch(() => {});
    rawTrack.enabled = !this.isMuted;
    this.startAudioMeter(rawOnlyStream);
    this.callbacks.onDiagLog?.(`RNNoise fallback to browser NS (level=${this.rnnoiseLevel})`);
    return rawTrack;
  }

  async setRnnoiseLevel(level: NoiseSuppressionLevel): Promise<void> {
    const normalized = normalizeNoiseLevel(level);
    if (this.rnnoiseLevel === normalized && (this.rnnoisePipeline || !this.rawAudioTrack)) {
      return;
    }
    this.rnnoiseLevel = normalized;
    if (this.rnnoisePipeline) {
      this.rnnoisePipeline.setLevel(normalized);
      this.callbacks.onDiagLog?.(`RNNoise live level -> ${normalized}`);
    }
    if (this.rawAudioTrack) {
      await this.rawAudioTrack
        .applyConstraints({
          echoCancellation: true,
          noiseSuppression: normalized !== 'off',
          autoGainControl: true,
        })
        .catch(() => {});
    }
  }

  async prepareLocalMedia(
    withVideo: boolean,
    noiseSuppression: boolean | NoiseSuppressionLevel,
    micDeviceId?: string | null,
    camDeviceId?: string | null
  ): Promise<MediaStream | null> {
    if (this.destroyed) return null;
    this.rnnoiseLevel = normalizeNoiseLevel(noiseSuppression);
    if (micDeviceId !== undefined) this.preferredMicId = micDeviceId;
    if (camDeviceId !== undefined) this.preferredCamId = camDeviceId;

    if (this.prepareMediaPromise) {
      return this.prepareMediaPromise;
    }
    if (this.localStream && this.audioTrack && this.audioTrack.readyState === 'live') {
      return this.localStream;
    }

    const buildAudioConstraints = (): MediaTrackConstraints => {
      const useNs = this.rnnoiseLevel !== 'off';
      return {
        echoCancellation: true,
        autoGainControl: true,
        noiseSuppression: useNs,
        sampleRate: { ideal: 48000 },
        channelCount: { ideal: 1 },
        ...(this.preferredMicId ? { deviceId: { ideal: this.preferredMicId } } : {}),
      };
    };

    const task = (async (): Promise<MediaStream | null> => {
      try {
        const stream = await navigator.mediaDevices.getUserMedia({
          audio: buildAudioConstraints(),
          video: withVideo
            ? {
                width: { ideal: 1280 },
                height: { ideal: 720 },
                frameRate: { ideal: 30 },
                ...(this.preferredCamId ? { deviceId: { ideal: this.preferredCamId } } : {}),
              }
            : false,
        });
        if (this.destroyed) {
          stream.getTracks().forEach((t) => t.stop());
          return null;
        }
        const rawMic = stream.getAudioTracks()[0] ?? null;
        this.cameraTrack = stream.getVideoTracks()[0] ?? null;
        if (rawMic) {
          this.audioTrack = await this.setupProcessedAudioTrack(rawMic);
        }
        if (this.destroyed) {
          rawMic?.stop();
          this.audioTrack?.stop();
          this.audioTrack = null;
          this.cameraTrack?.stop();
          this.cameraTrack = null;
          return null;
        }
        this.rebuildLocalStream();
        return this.localStream;
      } catch {
        if (withVideo) {
          try {
            const audioOnly = await navigator.mediaDevices.getUserMedia({
              audio: buildAudioConstraints(),
              video: false,
            });
            if (this.destroyed) {
              audioOnly.getTracks().forEach((t) => t.stop());
              return null;
            }
            const rawMic = audioOnly.getAudioTracks()[0] ?? null;
            if (rawMic) {
              this.audioTrack = await this.setupProcessedAudioTrack(rawMic);
            }
            if (this.destroyed) {
              rawMic?.stop();
              this.audioTrack?.stop();
              this.audioTrack = null;
              return null;
            }
            this.rebuildLocalStream();
            this.emitMediaStatus('Камера недоступна · голосовой режим');
            return this.localStream;
          } catch {
            this.emitMediaStatus('Микрофон недоступен');
            return null;
          }
        }
        this.emitMediaStatus('Микрофон недоступен');
        return null;
      }
    })();

    this.prepareMediaPromise = task;
    try {
      return await task;
    } finally {
      if (this.prepareMediaPromise === task) {
        this.prepareMediaPromise = null;
      }
    }
  }

  async switchAudioInput(deviceId: string): Promise<boolean> {
    if (this.destroyed) return false;
    this.preferredMicId = deviceId;
    try {
      const s = await navigator.mediaDevices.getUserMedia({
        audio: {
          deviceId: { exact: deviceId },
          echoCancellation: true,
          autoGainControl: true,
          noiseSuppression: this.rnnoiseLevel !== 'off',
          sampleRate: { ideal: 48000 },
          channelCount: { ideal: 1 },
        },
        video: false,
      });
      if (this.destroyed) {
        s.getTracks().forEach((t) => t.stop());
        return false;
      }
      const rawNext = s.getAudioTracks()[0];
      if (!rawNext) {
        s.getTracks().forEach((t) => t.stop());
        return false;
      }
      this.rawAudioTrack?.stop();
      const processed = await this.setupProcessedAudioTrack(rawNext);
      if (this.destroyed) {
        s.getTracks().forEach((t) => t.stop());
        processed.stop();
        return false;
      }
      this.audioTrack = processed;
      if (this.audioSender) {
        await this.audioSender.replaceTrack(processed);
      }
      if (this.destroyed) return false;
      this.rebuildLocalStream();
      return true;
    } catch {
      return false;
    }
  }

  async switchVideoInput(deviceId: string): Promise<boolean> {
    if (this.destroyed) return false;
    this.preferredCamId = deviceId;
    if (!this.cameraTrack) return true;
    return this.setCameraEnabled(true);
  }

  private bindDataChannel(dc: RTCDataChannel): void {
    if (this.dataChannel && this.dataChannel !== dc) {
      try {
        this.dataChannel.onopen = null;
        this.dataChannel.onmessage = null;
        this.dataChannel.close();
      } catch {
        // ignore
      }
    }
    this.dataChannel = dc;
    dc.onopen = () => {
      if (this.destroyed) return;
      this.callbacks.onDiagLog?.(`DataChannel('${dc.label}') OPEN`);
      this.sendMediaStateSignal();
    };
    dc.onmessage = (ev) => {
      if (this.destroyed || typeof ev.data !== 'string') return;
      const msg = decodeDataChannelPayload(ev.data);
      if (msg) {
        this.handleParsedSignalingObject(msg);
      }
    };
  }

  async connectPeer(
    isOutgoing: boolean,
    connections: CallConnectionInfo[],
    p2pAllowed: boolean
  ): Promise<void> {
    if (this.destroyed) return;
    this.stopTone();
    this.isOutgoing = isOutgoing;

    if (this.pc) {
      return;
    }

    if (!this.localStream) {
      await this.prepareLocalMedia(false, this.rnnoiseLevel);
    }
    if (this.destroyed || this.pc) {
      return;
    }

    const iceServers = buildIceServersFromTelegram(connections);
    this.callbacks.onDiagLog?.(
      `connectPeer isOutgoing=${isOutgoing} p2p=${p2pAllowed} conns=${connections.length} iceServers=${iceServers.length}`
    );
    const pc = new RTCPeerConnection({
      iceServers,
      iceTransportPolicy: p2pAllowed ? 'all' : 'relay',
      bundlePolicy: 'max-bundle',
      rtcpMuxPolicy: 'require',
    });
    this.pc = pc;
    this.remoteStream = new MediaStream();

    // Unidirectional sendonly transceivers matching tgcalls v2 ContentNegotiation
    if (this.audioTrack) {
      const tr = pc.addTransceiver(this.audioTrack, {
        direction: 'sendonly',
        ...(this.localStream ? { streams: [this.localStream] } : {}),
      });
      this.audioSender = tr.sender;
    } else {
      const tr = pc.addTransceiver('audio', { direction: 'sendonly' });
      this.audioSender = tr.sender;
    }

    const initialVid = this.screenTrack ?? this.cameraTrack;
    if (initialVid) {
      const tr = pc.addTransceiver(initialVid, {
        direction: 'sendonly',
        ...(this.localStream ? { streams: [this.localStream] } : {}),
      });
      this.videoTransceiver = tr;
      this.videoSender = tr.sender;
    }

    if (isOutgoing) {
      this.bindDataChannel(pc.createDataChannel('data'));
    }
    pc.ondatachannel = (ev) => {
      this.bindDataChannel(ev.channel);
    };

    pc.ontrack = (ev) => {
      if (this.destroyed) return;
      const targetStream = this.remoteStream ?? new MediaStream();
      this.remoteStream = targetStream;
      for (const existing of targetStream.getTracks()) {
        if (existing.readyState === 'ended') {
          targetStream.removeTrack(existing);
        }
      }
      if (ev.streams && ev.streams[0]) {
        for (const t of ev.streams[0].getTracks()) {
          if (!targetStream.getTracks().some((x) => x.id === t.id)) {
            targetStream.addTrack(t);
          }
        }
      } else if (ev.track && !targetStream.getTracks().some((x) => x.id === ev.track.id)) {
        targetStream.addTrack(ev.track);
      }
      this.callbacks.onDiagLog?.(
        `ontrack kind=${ev.track.kind} id=${ev.track.id} muted=${ev.track.muted} tracks=${targetStream.getTracks().length}`
      );
      if (ev.track.kind === 'video' && ev.receiver) {
        try {
          const rcv = ev.receiver as RTCRtpReceiver & { playoutDelayHint?: number };
          if ('playoutDelayHint' in rcv) {
            rcv.playoutDelayHint = 0.04;
          }
        } catch {
          // ignore unsupported browser hint
        }
      }
      const hasLiveVideo = targetStream
        .getVideoTracks()
        .some((t) => t.readyState === 'live' && !t.muted);
      this.callbacks.onRemoteVideoActive(hasLiveVideo);
      this.callbacks.onRemoteStream(new MediaStream(targetStream.getTracks()));

      ev.track.onmute = () => {
        if (this.destroyed) return;
        const active =
          this.remoteStream?.getVideoTracks().some((t) => t.readyState === 'live' && !t.muted) ??
          false;
        this.callbacks.onRemoteVideoActive(active);
      };
      ev.track.onunmute = () => {
        if (this.destroyed) return;
        const active =
          this.remoteStream?.getVideoTracks().some((t) => t.readyState === 'live' && !t.muted) ??
          false;
        this.callbacks.onRemoteVideoActive(active);
      };
    };

    pc.onicecandidate = (ev) => {
      if (this.destroyed || !ev.candidate || !ev.candidate.candidate) return;
      this.sendSignal({
        '@type': 'Candidates',
        candidates: [{ sdpString: ev.candidate.candidate }],
      });
    };

    pc.oniceconnectionstatechange = () => {
      if (this.destroyed) return;
      this.callbacks.onDiagLog?.(`iceConnectionState=${pc.iceConnectionState} connState=${pc.connectionState}`);
    };

    pc.onconnectionstatechange = () => {
      if (this.destroyed) return;
      this.callbacks.onDiagLog?.(`connectionState=${pc.connectionState}`);
      if (this.disconnectRecoveryTimer !== null) {
        window.clearTimeout(this.disconnectRecoveryTimer);
        this.disconnectRecoveryTimer = null;
      }
      switch (pc.connectionState) {
        case 'connected':
          this.emitMediaStatus(
            this.cameraTrack || this.screenTrack ? 'HD Видео · E2EE' : 'HD Голос · E2EE'
          );
          this.startStatsLoop();
          break;
        case 'connecting':
          this.emitMediaStatus('установка медиа-канала...');
          break;
        case 'disconnected':
          this.emitMediaStatus('восстановление связи...');
          this.disconnectRecoveryTimer = window.setTimeout(() => {
            if (!this.destroyed && this.pc && this.pc.connectionState === 'disconnected') {
              const now = Date.now();
              if (now - this.lastIceRestartMs >= 8000) {
                this.lastIceRestartMs = now;
                void this.createAndSendOffer(true);
              }
            }
          }, this.isOutgoing ? 2600 : 4000);
          break;
        case 'failed':
          this.emitMediaStatus('переподключение ICE...');
          {
            const now = Date.now();
            if (now - this.lastIceRestartMs >= 8000) {
              this.lastIceRestartMs = now;
              void this.createAndSendOffer(true);
            }
          }
          break;
      }
    };

    // Replay any early signaling packets that arrived while DH/PC was initializing
    if (this.pendingSignals.length > 0) {
      const queued = this.pendingSignals.splice(0);
      for (const pkt of queued) {
        await this.handleIncomingSignaling(pkt);
      }
    }

    if (isOutgoing) {
      await this.createAndSendOffer(false);
    } else {
      await this.tryApplyRemoteDescription();
    }
  }

  private startStatsLoop(): void {
    if (this.statsTimer !== null) {
      window.clearInterval(this.statsTimer);
    }
    this.statsTicks = 0;
    this.statsTimer = window.setInterval(() => {
      if (this.destroyed || !this.pc) {
        return;
      }
      this.rnnoisePipeline?.ensureRunning();
      if (
        this.pc.connectionState !== 'connected' ||
        this.statsInFlight ||
        (typeof document !== 'undefined' && document.hidden)
      ) {
        return;
      }
      this.statsTicks += 1;
      this.statsInFlight = true;
      void this.pc
        .getStats()
        .then((report) => {
          if (this.destroyed) return;
          let rttMs: number | null = null;
          let txPkts = 0;
          let txBytes = 0;
          let rxPkts = 0;
          let rxBytes = 0;
          report.forEach((stat) => {
            if (
              stat.type === 'candidate-pair' &&
              (stat as { state?: string }).state === 'succeeded' &&
              typeof (stat as { currentRoundTripTime?: number }).currentRoundTripTime === 'number'
            ) {
              rttMs = Math.round(
                ((stat as { currentRoundTripTime: number }).currentRoundTripTime || 0) * 100
              ) * 10;
            } else if (stat.type === 'outbound-rtp') {
              const s = stat as { packetsSent?: number; bytesSent?: number };
              txPkts += s.packetsSent || 0;
              txBytes += s.bytesSent || 0;
            } else if (stat.type === 'inbound-rtp') {
              const s = stat as { packetsReceived?: number; bytesReceived?: number };
              rxPkts += s.packetsReceived || 0;
              rxBytes += s.bytesReceived || 0;
            }
          });
          const modeLabel =
            this.cameraTrack || this.screenTrack ? 'HD Видео' : 'HD Голос';
          if (rttMs !== null && rttMs >= 0) {
            this.emitMediaStatus(`${modeLabel} · ${rttMs} мс · E2EE`);
          }
          if (this.statsTicks <= 2 || this.statsTicks % 6 === 0) {
            const rn = this.rnnoisePipeline?.measureNoiseReduction();
            const rnStr = rn
              ? ` RNNoise(level=${this.rnnoiseLevel}, in=${rn.inDb}dB, out=${rn.outDb}dB, cut=${rn.reductionDb}dB)`
              : '';
            this.callbacks.onDiagLog?.(
              `RTP tx=${txPkts}/${txBytes}B rx=${rxPkts}/${rxBytes}B rtt=${rttMs ?? -1}ms${rnStr}`
            );
          }
        })
        .catch(() => {})
        .finally(() => {
          this.statsInFlight = false;
        });
    }, 5000);
  }

  private emitInitialSetupIfChanged(parsed: ParsedLocalSdp): void {
    const setupRole = this.isOutgoing ? 'actpass' : 'passive';
    const fps = parsed.fingerprints.map((f) => ({ ...f, setup: setupRole }));
    const iceKey = `${parsed.ufrag}:${parsed.pwd}:${fps.map((f) => f.fingerprint).join(',')}`;
    if (iceKey !== this.lastSentIceKey && parsed.ufrag && parsed.pwd && fps.length > 0) {
      this.lastSentIceKey = iceKey;
      this.sendSignal({
        '@type': 'InitialSetup',
        ufrag: parsed.ufrag,
        pwd: parsed.pwd,
        renomination: false,
        fingerprints: fps,
      });
    }
  }

  private sendMediaStateSignal(): void {
    const payload = {
      '@type': 'MediaState',
      muted: this.isMuted,
      lowBattery: false,
      videoState: this.cameraTrack ? 'active' : 'inactive',
      videoRotation: 0,
      screencastState: this.screenTrack ? 'active' : 'inactive',
    };
    this.sendSignal(payload);
    if (this.dataChannel && this.dataChannel.readyState === 'open') {
      try {
        this.dataChannel.send(JSON.stringify(payload));
      } catch {
        // ignore data channel send failure
      }
    }
  }

  private async createAndSendOffer(iceRestart: boolean): Promise<void> {
    if (!this.pc || this.destroyed) return;
    if (this.sdpBusy || this.pc.signalingState !== 'stable') {
      this.pendingRenegotiate = true;
      return;
    }
    this.sdpBusy = true;
    try {
      if (this.pendingLocalOfferExchangeId) {
        if (this.supersededOfferExchangeIds.size >= 64) {
          const oldest = this.supersededOfferExchangeIds.values().next().value;
          if (oldest !== undefined) this.supersededOfferExchangeIds.delete(oldest);
        }
        this.supersededOfferExchangeIds.add(this.pendingLocalOfferExchangeId);
      }
      const exchangeId = String(Math.floor(1 + Math.random() * 0x7fffffff));
      this.pendingLocalOfferExchangeId = exchangeId;
      this.localInitialOfferSent = true;

      const offer = await this.pc.createOffer({ iceRestart });
      await this.pc.setLocalDescription(offer);
      const sdp = this.pc.localDescription?.sdp || offer.sdp || '';
      const parsed = parseLocalSdpForTgcalls(sdp, this.isOutgoing ? 'actpass' : 'passive');
      if (parsed.sections.length > 0) {
        this.localPrimaryMid = parsed.sections[0].mid;
      }

      const remoteMids = new Set(Array.from(this.remoteChannels.values()).map((c) => c.mid));
      const outgoingContents = parsed.sections
        .filter(
          (s) =>
            s.kind !== 'application' &&
            !remoteMids.has(s.mid) &&
            !s.portZero &&
            (s.direction === 'sendonly' || s.direction === 'sendrecv') &&
            s.content &&
            Boolean(s.content.ssrc)
        )
        .map((s) => s.content as TgMediaContent);

      this.emitInitialSetupIfChanged(parsed);
      this.sendSignal({
        '@type': 'NegotiateChannels',
        exchangeId,
        contents: outgoingContents,
      });
      this.sendMediaStateSignal();
      this.callbacks.onDiagLog?.(
        `Local offer sent exchangeId=${exchangeId} iceRestart=${iceRestart} ssrcs=[${outgoingContents.map((c) => `${c.type}:${c.ssrc}`).join(',')}]`
      );
    } catch (err) {
      console.warn('[MirageCall] createAndSendOffer failed:', err);
      this.callbacks.onDiagLog?.(`createAndSendOffer ERR: ${String(err)}`);
    } finally {
      this.sdpBusy = false;
      await this.tryApplyRemoteDescription();
    }
  }

  private async tryApplyRemoteDescription(): Promise<void> {
    if (!this.pc || this.destroyed || this.sdpBusy) return;
    if (!this.remoteSetup || this.remoteNegotiateQueue.length === 0) {
      if (this.pendingRenegotiate && this.pc.signalingState === 'stable') {
        this.pendingRenegotiate = false;
        await this.createAndSendOffer(false);
      }
      return;
    }

    const next = this.remoteNegotiateQueue[0];

    if (next.isAnswer) {
      this.remoteNegotiateQueue.shift();
      if (
        this.pc.signalingState !== 'have-local-offer' ||
        next.exchangeId !== this.pendingLocalOfferExchangeId
      ) {
        this.callbacks.onDiagLog?.(
          `Drop stale NegotiateChannels answer exchangeId=${next.exchangeId} state=${this.pc.signalingState}`
        );
        await this.tryApplyRemoteDescription();
        return;
      }

      this.sdpBusy = true;
      try {
        this.pendingLocalOfferExchangeId = null;
        for (const c of next.contents) {
          if (c.ssrc) {
            this.localAcceptedBySsrc.set(c.ssrc, c);
          }
        }
        const localSdp = this.pc.localDescription?.sdp || '';
        const localParsed = parseLocalSdpForTgcalls(localSdp);
        const synthesized = synthesizeRemoteSdpFromTgcalls(
          this.remoteSetup,
          this.remoteChannels,
          'answer',
          this.isOutgoing,
          localParsed.sections,
          this.localAcceptedBySsrc,
          next.contents
        );
        if (!synthesized) {
          this.callbacks.onDiagLog?.('Failed to synthesize remote answer SDP');
          return;
        }
        this.callbacks.onDiagLog?.(`setRemoteDescription(answer) exchangeId=${next.exchangeId}`);
        await this.pc.setRemoteDescription({ type: 'answer', sdp: synthesized });
        this.callbacks.onDiagLog?.(
          `setRemoteDescription(answer) OK pendingIce=${this.pendingIce.length}`
        );
        await this.flushPendingIce();
      } catch (err) {
        this.callbacks.onDiagLog?.(`setRemoteDescription(answer) ERR: ${String(err)}`);
        console.warn('[MirageCall] setRemoteDescription(answer) failed:', err);
      } finally {
        this.sdpBusy = false;
        await this.tryApplyRemoteDescription();
      }
      return;
    }

    // Incoming remote OFFER (peer's outgoing audio/video channels!)
    if (this.pc.signalingState === 'have-local-offer') {
      if (this.isOutgoing) {
        // Glare: caller waits until its pending local offer gets answered first
        return;
      }
      // Callee rolls back its pending offer and answers caller's offer
      this.sdpBusy = true;
      try {
        if (this.pendingLocalOfferExchangeId) {
          this.supersededOfferExchangeIds.add(this.pendingLocalOfferExchangeId);
          this.pendingLocalOfferExchangeId = null;
        }
        await this.pc.setLocalDescription({ type: 'rollback' });
        this.pendingRenegotiate = true;
      } catch (err) {
        this.callbacks.onDiagLog?.(`rollback ERR: ${String(err)}`);
      } finally {
        this.sdpBusy = false;
      }
    }

    this.remoteNegotiateQueue.shift();
    this.sdpBusy = true;
    try {
      // Replace active set of peer's outgoing channels per tgcalls v2 spec
      for (const ch of this.remoteChannels.values()) {
        ch.active = false;
      }
      for (const c of next.contents) {
        if (!c.ssrc || c.ssrc === '0') continue;
        const existing = this.remoteChannels.get(c.ssrc);
        this.remoteChannels.set(c.ssrc, {
          ssrc: c.ssrc,
          mid: existing?.mid ?? `r${c.ssrc}`,
          content: c,
          active: true,
        });
      }

      const localSdp = this.pc.localDescription?.sdp || '';
      const localParsed = localSdp ? parseLocalSdpForTgcalls(localSdp) : { sections: [] as ParsedLocalSection[] };
      const synthesizedOffer = synthesizeRemoteSdpFromTgcalls(
        this.remoteSetup,
        this.remoteChannels,
        'offer',
        this.isOutgoing,
        localParsed.sections,
        this.localAcceptedBySsrc
      );
      if (!synthesizedOffer) {
        this.callbacks.onDiagLog?.('Failed to synthesize remote offer SDP');
        return;
      }

      this.callbacks.onDiagLog?.(
        `setRemoteDescription(offer) exchangeId=${next.exchangeId} remoteSsrcs=[${next.contents.map((c) => `${c.type}:${c.ssrc}`).join(',')}]`
      );
      await this.pc.setRemoteDescription({ type: 'offer', sdp: synthesizedOffer });
      await this.flushPendingIce();

      const answer = await this.pc.createAnswer();
      await this.pc.setLocalDescription(answer);
      const ansSdp = this.pc.localDescription?.sdp || answer.sdp || '';
      const ansParsed = parseLocalSdpForTgcalls(ansSdp, this.isOutgoing ? 'actpass' : 'passive');
      if (ansParsed.sections.length > 0) {
        this.localPrimaryMid = ansParsed.sections[0].mid;
      }

      const remoteByMid = new Map<string, RemoteChannelEntry>();
      for (const ch of this.remoteChannels.values()) {
        if (ch.active) remoteByMid.set(ch.mid, ch);
      }
      const acceptedRemoteContents: TgMediaContent[] = [];
      for (const sec of ansParsed.sections) {
        const ch = remoteByMid.get(sec.mid);
        if (ch && !sec.portZero && sec.content) {
          acceptedRemoteContents.push({
            type: ch.content.type,
            ssrc: ch.ssrc,
            ...(ch.content.ssrcGroups ? { ssrcGroups: ch.content.ssrcGroups } : {}),
            payloadTypes: sec.content.payloadTypes,
            rtpExtensions: sec.content.rtpExtensions,
          });
        }
      }

      this.emitInitialSetupIfChanged(ansParsed);
      this.sendSignal({
        '@type': 'NegotiateChannels',
        exchangeId: next.exchangeId,
        contents: acceptedRemoteContents,
      });
      this.callbacks.onDiagLog?.(
        `Sent NegotiateChannels ANSWER exchangeId=${next.exchangeId} acceptedSsrcs=[${acceptedRemoteContents.map((c) => `${c.type}:${c.ssrc}`).join(',')}]`
      );

      // Callee offers its own outgoing mic/cam right after answering caller's first offer
      if (!this.localInitialOfferSent) {
        this.pendingRenegotiate = true;
      }
    } catch (err) {
      this.callbacks.onDiagLog?.(`setRemoteDescription(offer) ERR: ${String(err)}`);
      console.warn('[MirageCall] setRemoteDescription(offer) failed:', err);
    } finally {
      this.sdpBusy = false;
      await this.tryApplyRemoteDescription();
    }
  }

  private resolveRemoteSdpMid(candidateMid?: string | null): string {
    const sdp = this.pc?.remoteDescription?.sdp;
    if (sdp) {
      const mids: string[] = [];
      for (const line of sdp.split(/\r?\n/)) {
        if (line.startsWith('a=mid:')) {
          mids.push(line.slice(6).trim());
        }
      }
      if (candidateMid && mids.includes(candidateMid)) {
        return candidateMid;
      }
      if (mids.length > 0) {
        return mids[0];
      }
    }
    return candidateMid || this.localPrimaryMid || '0';
  }

  private async flushPendingIce(): Promise<void> {
    if (!this.pc || !this.pc.remoteDescription) return;
    for (const cand of this.pendingIce.splice(0)) {
      const resolvedMid = this.resolveRemoteSdpMid(cand.sdpMid);
      await this.pc
        .addIceCandidate({
          ...cand,
          sdpMid: resolvedMid,
        })
        .catch((err) => {
          this.callbacks.onDiagLog?.(`addIceCandidate(queued) ERR: ${String(err)}`);
        });
    }
  }

  async handleIncomingSignaling(dataBase64: string): Promise<void> {
    if (this.destroyed) return;
    const msg = decodeJsonBase64(dataBase64);
    if (!msg) return;
    const kind = String(msg['@type'] || msg['type'] || '');

    if (kind === 'MediaState' || kind === 'mediaState') {
      this.handleParsedSignalingObject(msg);
      return;
    }

    if (!this.pc) {
      if (this.pendingSignals.length >= 64) {
        this.pendingSignals.shift();
      }
      this.pendingSignals.push(dataBase64);
      return;
    }

    this.handleParsedSignalingObject(msg);
  }

  private handleParsedSignalingObject(msg: Record<string, unknown>): void {
    if (this.destroyed) return;
    const kind = String(msg['@type'] || msg['type'] || '');

    if (kind === 'MediaState' || kind === 'mediaState') {
      const vState = String(msg['videoState'] || 'inactive');
      const sState = String(msg['screencastState'] || 'inactive');
      this.callbacks.onRemoteVideoActive(vState === 'active' || sState === 'active');
      return;
    }

    if (!this.pc) return;

    if (kind === 'InitialSetup' || kind === 'initialSetup') {
      const ufrag = typeof msg['ufrag'] === 'string' ? msg['ufrag'] : '';
      const pwd = typeof msg['pwd'] === 'string' ? msg['pwd'] : '';
      const fpsRaw = Array.isArray(msg['fingerprints']) ? msg['fingerprints'] : [];
      const fingerprints: TgDtlsFingerprint[] = [];
      for (const fp of fpsRaw) {
        if (!fp || typeof fp !== 'object') continue;
        const f = fp as Record<string, unknown>;
        if (typeof f['hash'] === 'string' && typeof f['fingerprint'] === 'string') {
          fingerprints.push({
            hash: f['hash'].toLowerCase(),
            setup: typeof f['setup'] === 'string' ? f['setup'] : 'actpass',
            fingerprint: f['fingerprint'],
          });
        }
      }
      if (ufrag && pwd && fingerprints.length > 0) {
        this.remoteSetup = { ufrag, pwd, fingerprints };
        void this.tryApplyRemoteDescription();
      } else {
        console.warn('[MirageCall] Incomplete InitialSetup payload:', msg);
      }
      return;
    }

    if (kind === 'NegotiateChannels' || kind === 'negotiateChannels') {
      const exIdRaw = msg['exchangeId'];
      const exchangeId =
        typeof exIdRaw === 'string'
          ? exIdRaw
          : typeof exIdRaw === 'number'
            ? String(Math.trunc(exIdRaw))
            : '0';
      const contents = parseRemoteTgMediaContents(msg['contents']);

      if (this.supersededOfferExchangeIds.has(exchangeId)) {
        return;
      }

      const isAnswer =
        this.pendingLocalOfferExchangeId !== null && exchangeId === this.pendingLocalOfferExchangeId;

      if (!isAnswer && contents.some((c) => c.type === 'video')) {
        this.callbacks.onRemoteVideoActive(true);
      }

      if (this.remoteNegotiateQueue.length >= 32) {
        this.remoteNegotiateQueue.shift();
      }
      const item = { exchangeId, contents, isAnswer };
      if (isAnswer) {
        this.remoteNegotiateQueue.unshift(item);
      } else {
        this.remoteNegotiateQueue.push(item);
      }
      void this.tryApplyRemoteDescription();
      return;
    }

    const candArray = (msg['candidates'] ?? msg['iceCandidates']) as unknown;
    if ((kind === 'Candidates' || kind === 'CandidatesList' || Array.isArray(candArray)) && Array.isArray(candArray)) {
      void this.ingestCandidateList(candArray as Array<Record<string, unknown>>);
    }
  }

  private async ingestCandidateList(list: Array<Record<string, unknown>>): Promise<void> {
    if (!this.pc) return;
    for (const raw of list) {
      let candidateStr =
        typeof raw['sdpString'] === 'string'
          ? raw['sdpString']
          : typeof raw['candidate'] === 'string'
            ? raw['candidate']
            : '';
      if (!candidateStr) continue;
      if (candidateStr.startsWith('a=')) {
        candidateStr = candidateStr.slice(2);
      }
      const init: RTCIceCandidateInit = {
        candidate: candidateStr,
        sdpMid:
          typeof raw['sdpMid'] === 'string'
            ? raw['sdpMid']
            : this.pc.remoteDescription
              ? this.resolveRemoteSdpMid(null)
              : undefined,
        sdpMLineIndex: typeof raw['sdpMLineIndex'] === 'number' ? raw['sdpMLineIndex'] : 0,
      };
      if (this.pc.remoteDescription) {
        await this.pc.addIceCandidate(init).catch((err) => {
          // Ignore unresolvable *.reflector hostnames while logging unexpected errors
          if (!candidateStr.includes('.reflector')) {
            this.callbacks.onDiagLog?.(`addIceCandidate ERR: ${String(err)}`);
          }
        });
      } else {
        if (this.pendingIce.length >= 64) {
          this.pendingIce.shift();
        }
        this.pendingIce.push(init);
      }
    }
  }

  setMuted(muted: boolean): void {
    this.isMuted = muted;
    if (this.audioTrack) {
      this.audioTrack.enabled = !muted;
    }
    if (this.rawAudioTrack) {
      this.rawAudioTrack.enabled = !muted;
    }
    this.sendMediaStateSignal();
  }

  async setCameraEnabled(enabled: boolean): Promise<boolean> {
    if (this.destroyed) return false;
    if (enabled) {
      try {
        const camStream = await navigator.mediaDevices.getUserMedia({
          video: {
            width: { ideal: 1280 },
            height: { ideal: 720 },
            frameRate: { ideal: 30 },
            ...(this.preferredCamId ? { deviceId: { ideal: this.preferredCamId } } : {}),
          },
          audio: false,
        });
        if (this.destroyed) {
          camStream.getTracks().forEach((t) => t.stop());
          return false;
        }
        const track = camStream.getVideoTracks()[0];
        if (!track) return false;

        if (this.screenTrack) {
          this.screenTrack.stop();
          this.screenTrack = null;
        }
        if (this.cameraTrack) {
          this.cameraTrack.stop();
        }
        this.cameraTrack = track;
        this.rebuildLocalStream();
        await this.attachOrReplaceVideoTrack(track);
        this.sendMediaStateSignal();
        this.callbacks.onMediaStatus('HD Видео · E2EE');
        return true;
      } catch {
        this.callbacks.onMediaStatus('Не удалось включить камеру');
        return false;
      }
    } else {
      if (this.cameraTrack) {
        this.cameraTrack.stop();
        this.cameraTrack = null;
      }
      this.rebuildLocalStream();
      if (!this.screenTrack) {
        await this.attachOrReplaceVideoTrack(null);
        this.sendMediaStateSignal();
        this.callbacks.onMediaStatus('HD Opus · E2EE');
      }
      return false;
    }
  }

  async setScreenShareEnabled(enabled: boolean, onEndedByOs?: () => void): Promise<boolean> {
    if (this.destroyed) return false;
    if (enabled) {
      try {
        const dispStream = await navigator.mediaDevices.getDisplayMedia({
          video: {
            frameRate: { ideal: 60, max: 60 },
            width: { ideal: 1920, max: 2560 },
            height: { ideal: 1080, max: 1440 },
          },
          audio: false,
        });
        if (this.destroyed) {
          dispStream.getTracks().forEach((t) => t.stop());
          return false;
        }
        const track = dispStream.getVideoTracks()[0];
        if (!track) return false;
        try {
          track.contentHint = 'motion';
        } catch {
          // ignore unsupported contentHint
        }
        if (this.screenTrack) {
          this.screenTrack.stop();
        }
        this.screenTrack = track;
        track.onended = () => {
          if (this.destroyed) return;
          this.screenTrack = null;
          this.rebuildLocalStream();
          void this.attachOrReplaceVideoTrack(this.cameraTrack);
          this.sendMediaStateSignal();
          onEndedByOs?.();
        };
        this.rebuildLocalStream();
        await this.attachOrReplaceVideoTrack(track);
        this.sendMediaStateSignal();
        this.callbacks.onMediaStatus('Демонстрация экрана · E2EE');
        return true;
      } catch {
        return false;
      }
    } else {
      if (this.screenTrack) {
        this.screenTrack.onended = null;
        this.screenTrack.stop();
        this.screenTrack = null;
      }
      this.rebuildLocalStream();
      await this.attachOrReplaceVideoTrack(this.cameraTrack);
      this.sendMediaStateSignal();
      this.callbacks.onMediaStatus(this.cameraTrack ? 'HD Видео · E2EE' : 'HD Opus · E2EE');
      return false;
    }
  }

  private rebuildLocalStream(): void {
    const tracks: MediaStreamTrack[] = [];
    if (this.audioTrack && this.audioTrack.readyState === 'live') {
      tracks.push(this.audioTrack);
    }
    const activeVid = this.screenTrack ?? this.cameraTrack;
    if (activeVid && activeVid.readyState === 'live') {
      tracks.push(activeVid);
    }
    this.localStream = tracks.length > 0 ? new MediaStream(tracks) : null;
    this.callbacks.onLocalStream(this.localStream);
  }

  private async attachOrReplaceVideoTrack(track: MediaStreamTrack | null): Promise<void> {
    if (!this.pc || this.destroyed) return;
    try {
      const trStopped =
        this.videoTransceiver &&
        ((this.videoTransceiver as { stopped?: boolean }).stopped ||
          this.videoTransceiver.currentDirection === 'stopped');
      if (trStopped) {
        this.videoTransceiver = null;
        this.videoSender = null;
      }
      if (this.videoTransceiver && this.videoSender) {
        await this.videoSender.replaceTrack(track);
        const targetDir = track ? 'sendonly' : 'inactive';
        if (this.videoTransceiver.direction !== targetDir) {
          this.videoTransceiver.direction = targetDir;
          await this.createAndSendOffer(false);
        }
      } else if (track && this.localStream) {
        const tr = this.pc.addTransceiver(track, {
          direction: 'sendonly',
          streams: [this.localStream],
        });
        this.videoTransceiver = tr;
        this.videoSender = tr.sender;
        await this.createAndSendOffer(false);
      }
      if (track && this.videoSender) {
        try {
          const params = this.videoSender.getParameters();
          if (params.encodings && params.encodings.length > 0) {
            params.encodings[0].maxFramerate = 60;
            params.encodings[0].maxBitrate = this.screenTrack ? 5_000_000 : 2_200_000;
            (params as RTCRtpSendParameters & { degradationPreference?: string }).degradationPreference =
              'maintain-framerate';
            await this.videoSender.setParameters(params);
          }
        } catch {
          // ignore if sender does not allow encoding tuning
        }
      }
    } catch {
      // Ignore renegotiation race
    }
  }

  private startAnalyserMeter(analyser: AnalyserNode): void {
    if (this.levelTimer !== null) {
      window.clearInterval(this.levelTimer);
      this.levelTimer = null;
    }
    const buf = new Uint8Array(analyser.frequencyBinCount);
    let lastEmit = -1;
    this.levelTimer = window.setInterval(() => {
      if (
        this.destroyed ||
        !this.meterActive ||
        (typeof document !== 'undefined' && document.hidden) ||
        this.isMuted
      ) {
        if (lastEmit !== 0) {
          lastEmit = 0;
          this.audioLevelListener?.(0);
          this.callbacks.onAudioLevel?.(0);
        }
        return;
      }
      analyser.getByteTimeDomainData(buf);
      let sum = 0;
      for (let i = 0; i < buf.length; i++) {
        const v = (buf[i] - 128) / 128;
        sum += v * v;
      }
      const raw = Math.min(1, Math.sqrt(sum / buf.length) * 3.6);
      const rms = Math.round(raw * 50) / 50;
      if (Math.abs(rms - lastEmit) >= 0.02) {
        lastEmit = rms;
        this.audioLevelListener?.(rms);
        this.callbacks.onAudioLevel?.(rms);
      }
    }, 100);
  }

  private startAudioMeter(stream: MediaStream): void {
    if (this.levelTimer !== null) {
      window.clearInterval(this.levelTimer);
      this.levelTimer = null;
    }
    try {
      this.meterSource?.disconnect();
      this.meterAnalyser?.disconnect();
    } catch {
      // ignore disconnect
    }
    this.meterSource = null;
    this.meterAnalyser = null;
    if (stream.getAudioTracks().length === 0) return;
    try {
      const ctx = this.audioCtx && this.audioCtx.state !== 'closed' ? this.audioCtx : new AudioContext();
      this.audioCtx = ctx;
      const src = ctx.createMediaStreamSource(stream);
      const analyser = ctx.createAnalyser();
      analyser.fftSize = 256;
      src.connect(analyser);
      this.meterSource = src;
      this.meterAnalyser = analyser;
      this.startAnalyserMeter(analyser);
    } catch {
      // Ignore audio meter error
    }
  }

  private sendSignal(payload: Record<string, unknown>): void {
    if (this.destroyed) return;
    try {
      this.callbacks.onSendSignaling(encodeJsonBase64(payload));
    } catch {
      // ignore
    }
  }

  destroy(): void {
    this.destroyed = true;
    this.stopTone();
    if (this.levelTimer !== null) {
      window.clearInterval(this.levelTimer);
      this.levelTimer = null;
    }
    if (this.statsTimer !== null) {
      window.clearInterval(this.statsTimer);
      this.statsTimer = null;
    }
    if (this.disconnectRecoveryTimer !== null) {
      window.clearTimeout(this.disconnectRecoveryTimer);
      this.disconnectRecoveryTimer = null;
    }
    this.prepareMediaPromise = null;
    try {
      this.meterSource?.disconnect();
      this.meterAnalyser?.disconnect();
    } catch {
      // ignore disconnect
    }
    this.meterSource = null;
    this.meterAnalyser = null;
    this.rnnoisePipeline?.destroy();
    this.rnnoisePipeline = null;
    this.cameraTrack?.stop();
    this.screenTrack?.stop();
    this.rawAudioTrack?.stop();
    this.audioTrack?.stop();
    this.localStream?.getTracks().forEach((t) => t.stop());
    this.localStream = null;
    this.remoteStream = null;
    this.cameraTrack = null;
    this.screenTrack = null;
    this.rawAudioTrack = null;
    this.audioTrack = null;
    this.videoTransceiver = null;
    this.audioSender = null;
    this.videoSender = null;
    if (this.dataChannel) {
      this.dataChannel.onopen = null;
      this.dataChannel.onmessage = null;
      try {
        this.dataChannel.close();
      } catch {
        // ignore
      }
      this.dataChannel = null;
    }
    this.audioLevelListener = null;
    this.lastMediaStatus = '';
    this.statsInFlight = false;
    this.lastIceRestartMs = 0;
    this.pendingSignals = [];
    this.pendingIce = [];
    this.remoteSetup = null;
    this.remoteNegotiateQueue = [];
    this.remoteChannels.clear();
    this.localAcceptedBySsrc.clear();
    this.supersededOfferExchangeIds.clear();
    this.pendingLocalOfferExchangeId = null;
    this.localInitialOfferSent = false;
    this.pendingRenegotiate = false;
    this.sdpBusy = false;
    if (this.pc) {
      this.pc.onicecandidate = null;
      this.pc.ontrack = null;
      this.pc.oniceconnectionstatechange = null;
      this.pc.onconnectionstatechange = null;
      this.pc.ondatachannel = null;
      this.pc.onnegotiationneeded = null;
      try {
        this.pc.close();
      } catch {
        // ignore
      }
      this.pc = null;
    }
    if (this.audioCtx) {
      void this.audioCtx.close().catch(() => {});
      this.audioCtx = null;
    }
  }
}
