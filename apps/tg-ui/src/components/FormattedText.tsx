import React, { useMemo, useState } from 'react';
import { MirageApiClient } from '../api/mirageClient';
import { ChatRecord, MessageEntityRecord } from '../types/mirage';
import { StickerPlayer } from './StickerPlayer';
import { renderTextWithAppleEmojis } from './AppleEmoji';
import { isAllowedExternalUrl, normalizeExternalUrl, openExternalUrl } from '../utils/openExternal';

interface FormattedTextProps {
  text: string;
  entities?: MessageEntityRecord[];
  apiClient: MirageApiClient | null;
  chats?: ChatRecord[];
  onNavigateToChat?: (chatId: number, messageId?: number) => void;
  onOpenMention?: (username: string) => void;
}

const TOKEN_RE =
  /(\[[^\]]+\]\(tg:\/\/emoji\?id=\d+\)|https?:\/\/[^\s<>"']+|(?:^|[\s(])t\.me\/[a-zA-Z0-9_/+]+|(?:^|[\s(])@[a-zA-Z0-9_]{3,32})/g;

function normalizeUrl(rawUrl: string): string {
  return normalizeExternalUrl(rawUrl);
}

function renderInlineFallback(
  rawText: string,
  apiClient: MirageApiClient | null,
  chats: ChatRecord[] | undefined,
  onNavigateToChat: ((chatId: number, msgId?: number) => void) | undefined,
  onOpenMention: ((username: string) => void) | undefined,
  keyPrefix: string
): React.ReactNode {
  TOKEN_RE.lastIndex = 0;
  const parts: React.ReactNode[] = [];
  let last = 0;
  let m: RegExpExecArray | null;
  let idx = 0;

  while ((m = TOKEN_RE.exec(rawText)) !== null) {
    let tok = m[0];
    let tokStart = m.index;
    const leadMatch = tok.match(/^([\s(]+)(.*)$/);
    if (leadMatch && !tok.startsWith('http') && !tok.startsWith('[')) {
      tok = leadMatch[2];
      tokStart += leadMatch[1].length;
    }

    if (tokStart > last) {
      parts.push(
        <React.Fragment key={`${keyPrefix}_tx_${idx++}`}>
          {renderTextWithAppleEmojis(rawText.slice(last, tokStart), undefined, `${keyPrefix}_a${idx}`)}
        </React.Fragment>
      );
    }

    const emojiMatch = tok.match(/^\[([^\]]+)\]\(tg:\/\/emoji\?id=(\d+)\)$/);
    if (emojiMatch) {
      const fallbackEmoji = emojiMatch[1];
      const docIdStr = emojiMatch[2];
      if (apiClient) {
        parts.push(
          <span
            key={`${keyPrefix}_ce_${idx++}`}
            style={{ display: 'inline-flex', verticalAlign: 'text-bottom', margin: '0 1px' }}
          >
            <StickerPlayer
              src={apiClient.getDocumentUrl(docIdStr)}
              fallbackSrc={apiClient.getDocumentThumbUrl(docIdStr)}
              format="auto"
              emoji={fallbackEmoji}
              size={19}
              lazy
              hoverPlay
              playMode="once"
            />
          </span>
        );
      } else {
        parts.push(fallbackEmoji);
      }
    } else if (tok.startsWith('@')) {
      const uname = tok.slice(1);
      const localChat = chats?.find(
        (c) => (c.username || '').toLowerCase() === uname.toLowerCase()
      );
      parts.push(
        <a
          key={`${keyPrefix}_m_${idx++}`}
          href={`https://t.me/${uname}`}
          title={localChat ? localChat.title : `https://t.me/${uname}`}
          className="ios-rt-mention"
          onClick={(e) => {
            e.preventDefault();
            e.stopPropagation();
            if (onOpenMention) {
              onOpenMention(uname);
            } else if (localChat && onNavigateToChat) {
              onNavigateToChat(localChat.chat_id);
            } else {
              void openExternalUrl(`https://t.me/${uname}`);
            }
          }}
        >
          {tok}
        </a>
      );
    } else {
      const href = normalizeUrl(tok);
      if (isAllowedExternalUrl(href)) {
        parts.push(
          <a
            key={`${keyPrefix}_u_${idx++}`}
            href={href}
            title={href}
            className="ios-rt-link"
            onClick={(e) => {
              e.preventDefault();
              e.stopPropagation();
              void openExternalUrl(href);
            }}
          >
            {tok}
          </a>
        );
      } else {
        parts.push(<span key={`${keyPrefix}_u_${idx++}`}>{tok}</span>);
      }
    }
    last = m.index + m[0].length;
  }

  if (parts.length === 0) return renderTextWithAppleEmojis(rawText, undefined, `${keyPrefix}_all`);
  if (last < rawText.length) {
    parts.push(
      <React.Fragment key={`${keyPrefix}_tail`}>
        {renderTextWithAppleEmojis(rawText.slice(last), undefined, `${keyPrefix}_t`)}
      </React.Fragment>
    );
  }
  return parts;
}

interface NormalizedEntity extends MessageEntityRecord {
  _idx: number;
  _start: number;
  _end: number;
}

interface AtomSegment {
  key: string;
  start: number;
  end: number;
  slice: string;
  active: NormalizedEntity[];
  blockOwner: number | null;
  blockKind: 'blockquote' | 'pre' | null;
}

const FormattedTextInner: React.FC<FormattedTextProps> = ({
  text,
  entities,
  apiClient,
  chats,
  onNavigateToChat,
  onOpenMention,
}) => {
  const [revealedSpoilers, setRevealedSpoilers] = useState<Record<number, boolean>>({});

  const segments = useMemo<AtomSegment[] | null>(() => {
    if (!text || !entities || entities.length === 0) return null;
    const normalized: NormalizedEntity[] = entities
      .map((e, idx) => {
        const start = Math.max(0, Math.min(text.length, e.offset));
        const end = Math.max(start, Math.min(text.length, start + e.length));
        return { ...e, _idx: idx, _start: start, _end: end };
      })
      .filter((e) => e._end > e._start);

    if (normalized.length === 0) return null;

    const cutSet = new Set<number>([0, text.length]);
    for (const e of normalized) {
      cutSet.add(e._start);
      cutSet.add(e._end);
    }
    const cuts = Array.from(cutSet).sort((a, b) => a - b);

    const outSegs: AtomSegment[] = [];
    for (let i = 0; i < cuts.length - 1; i++) {
      const start = cuts[i];
      const end = cuts[i + 1];
      if (end <= start) continue;
      const active = normalized.filter((e) => e._start <= start && e._end >= end);
      const blockEnt = active.find((e) => e.kind === 'blockquote' || e.kind === 'pre');
      outSegs.push({
        key: `seg_${start}_${end}`,
        start,
        end,
        slice: text.slice(start, end),
        active,
        blockOwner: blockEnt ? blockEnt._idx : null,
        blockKind:
          blockEnt?.kind === 'blockquote'
            ? 'blockquote'
            : blockEnt?.kind === 'pre'
              ? 'pre'
              : null,
      });
    }
    return outSegs;
  }, [text, entities]);

  const fallbackRendered = useMemo(() => {
    if (!text || segments !== null) return null;
    return renderInlineFallback(text, apiClient, chats, onNavigateToChat, onOpenMention, 'fb');
  }, [text, segments, apiClient, chats, onNavigateToChat, onOpenMention]);

  if (!text) return null;

  if (segments === null) {
    return <>{fallbackRendered}</>;
  }

  const renderAtom = (seg: AtomSegment): React.ReactNode => {
    const ce = seg.active.find((e) => e.kind === 'custom_emoji' && e.custom_emoji_id_str);
    // Skip trailing sub-slices of an already-rendered custom emoji if split by another entity
    if (ce && seg.start > ce._start) {
      return null;
    }

    const activeSet = new Set(seg.active.map((e) => e.kind));
    let node: React.ReactNode;
    if (ce && ce.custom_emoji_id_str && apiClient && seg.start === ce._start) {
      const fullEmoji = text.slice(ce._start, ce._end) || seg.slice;
      node = (
        <span
          key={`${seg.key}_ce`}
          style={{ display: 'inline-flex', verticalAlign: 'text-bottom', margin: '0 1px' }}
          title={fullEmoji}
        >
          <StickerPlayer
            src={apiClient.getDocumentUrl(ce.custom_emoji_id_str)}
            fallbackSrc={apiClient.getDocumentThumbUrl(ce.custom_emoji_id_str)}
            format="auto"
            emoji={fullEmoji}
            size={19}
            lazy
            hoverPlay
            playMode="once"
          />
        </span>
      );
    } else {
      node =
        activeSet.has('code') || activeSet.has('pre')
          ? seg.slice
          : renderTextWithAppleEmojis(seg.slice, undefined, `${seg.key}_ae`);
    }

    if (activeSet.has('code')) {
      node = <code className="ios-rt-code">{node}</code>;
    }
    if (activeSet.has('bold')) {
      node = <strong>{node}</strong>;
    }
    if (activeSet.has('italic')) {
      node = <em>{node}</em>;
    }
    if (activeSet.has('underline')) {
      node = <u>{node}</u>;
    }
    if (activeSet.has('strike')) {
      node = <s>{node}</s>;
    }

    const spoilerEnt = seg.active.find((e) => e.kind === 'spoiler');
    if (spoilerEnt) {
      const revealed = Boolean(revealedSpoilers[spoilerEnt._idx]);
      node = (
        <span
          className={`ios-rt-spoiler ${revealed ? 'revealed' : ''}`}
          title={revealed ? undefined : 'Нажмите, чтобы показать скрытый текст'}
          onClick={(e) => {
            if (!revealed) {
              e.stopPropagation();
              setRevealedSpoilers((prev) => ({ ...prev, [spoilerEnt._idx]: true }));
            }
          }}
        >
          {node}
        </span>
      );
    }

    const linkEnt = seg.active.find(
      (e) => e.kind === 'text_url' || e.kind === 'url' || e.kind === 'mention' || e.kind === 'hashtag'
    );
    if (linkEnt) {
      if (linkEnt.kind === 'text_url' && linkEnt.url) {
        const href = normalizeUrl(linkEnt.url);
        if (isAllowedExternalUrl(href)) {
          node = (
            <a
              href={href}
              title={href}
              className="ios-rt-link"
              onClick={(e) => {
                e.preventDefault();
                e.stopPropagation();
                void openExternalUrl(href);
              }}
            >
              {node}
            </a>
          );
        }
      } else if (linkEnt.kind === 'url') {
        const rawUrlSlice = text.slice(linkEnt._start, linkEnt._end);
        const href = normalizeUrl(rawUrlSlice);
        if (isAllowedExternalUrl(href)) {
          node = (
            <a
              href={href}
              title={href}
              className="ios-rt-link"
              onClick={(e) => {
                e.preventDefault();
                e.stopPropagation();
                void openExternalUrl(href);
              }}
            >
              {node}
            </a>
          );
        }
      } else if (linkEnt.kind === 'mention') {
        const mentionText = text.slice(linkEnt._start, linkEnt._end).trim();
        const uname = mentionText.startsWith('@') ? mentionText.slice(1) : mentionText;
        const localChat = chats?.find(
          (c) => (c.username || '').toLowerCase() === uname.toLowerCase()
        );
        const tgUserMatch = linkEnt.url?.match(/^tg:\/\/user\?id=(\d+)$/);
        const rawMentionHref = linkEnt.url || `https://t.me/${uname}`;
        const safeMentionHref = isAllowedExternalUrl(rawMentionHref)
          ? rawMentionHref
          : `https://t.me/${uname}`;
        node = (
          <a
            href={safeMentionHref}
            title={localChat ? localChat.title : safeMentionHref}
            className="ios-rt-mention"
            onClick={(e) => {
              e.preventDefault();
              e.stopPropagation();
              if (onOpenMention) {
                onOpenMention(uname);
              } else if (localChat && onNavigateToChat) {
                onNavigateToChat(localChat.chat_id);
              } else if (tgUserMatch && onNavigateToChat) {
                onNavigateToChat(Number(tgUserMatch[1]));
              } else {
                void openExternalUrl(`https://t.me/${uname}`);
              }
            }}
          >
            {node}
          </a>
        );
      } else if (linkEnt.kind === 'hashtag') {
        node = <span className="ios-rt-hashtag">{node}</span>;
      }
    }

    return <React.Fragment key={seg.key}>{node}</React.Fragment>;
  };

  // Group contiguous segments belonging to the same blockquote/pre block
  const out: React.ReactNode[] = [];
  let i = 0;
  while (i < segments.length) {
    const seg = segments[i];
    if (seg.blockOwner !== null && seg.blockKind !== null) {
      const owner = seg.blockOwner;
      const kind = seg.blockKind;
      const group: AtomSegment[] = [];
      while (i < segments.length && segments[i].blockOwner === owner) {
        group.push(segments[i]);
        i++;
      }
      if (kind === 'pre') {
        const rawCode = group.map((g) => g.slice).join('');
        const lang =
          group
            .flatMap((g) => g.active)
            .find((e) => e.kind === 'pre' && e.url)
            ?.url?.trim() || '';
        out.push(
          <div key={`pre_${owner}_${group[0].key}`} className="ios-rt-pre-wrap" style={{ position: 'relative', margin: '4px 0' }}>
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', fontSize: 11, opacity: 0.72, padding: '2px 8px 0' }}>
              <span>{lang || 'code'}</span>
              <button
                type="button"
                className="ios-btn-ghost"
                style={{ height: 20, padding: '0 6px', fontSize: 10.5 }}
                onClick={(e) => {
                  e.stopPropagation();
                  void navigator.clipboard?.writeText(rawCode).catch(() => {});
                  const btn = e.currentTarget;
                  btn.textContent = 'Скопировано';
                  window.setTimeout(() => {
                    btn.textContent = 'Копировать';
                  }, 1200);
                }}
              >
                Копировать
              </button>
            </div>
            <pre className="ios-rt-pre" style={{ marginTop: 2 }}>
              {group.map(renderAtom)}
            </pre>
          </div>
        );
      } else {
        out.push(
          <blockquote key={`bq_${owner}_${group[0].key}`} className="ios-rt-quote">
            {group.map(renderAtom)}
          </blockquote>
        );
      }
    } else {
      out.push(renderAtom(seg));
      i++;
    }
  }

  return <>{out}</>;
};

export const FormattedText = React.memo(FormattedTextInner);
