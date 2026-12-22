import React, { useEffect, useImperativeHandle, useRef } from 'react';
import { getAppleEmojiStyle, lookupAppleEmoji } from './AppleEmoji';
import { MirageApiClient } from '../api/mirageClient';

const TRANSPARENT_PIXEL =
  'data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7';

const CUSTOM_EMOJI_TOKEN_RE = /\[([^\]]+)\]\(tg:\/\/emoji\?id=(\d+)\)/g;

interface IntlSegmenterLike {
  segment(input: string): Iterable<{ segment: string }>;
}

const SegmenterCtor =
  typeof Intl !== 'undefined'
    ? (Intl as unknown as {
        Segmenter?: new (locale?: string, opts?: { granularity: string }) => IntlSegmenterLike;
      }).Segmenter
    : undefined;

const GRAPHEME_SEG: IntlSegmenterLike | null =
  typeof SegmenterCtor === 'function' ? new SegmenterCtor(undefined, { granularity: 'grapheme' }) : null;

function createAppleEmojiImg(grapheme: string): HTMLImageElement | null {
  const coords = lookupAppleEmoji(grapheme);
  if (!coords) return null;
  const img = document.createElement('img');
  img.src = TRANSPARENT_PIXEL;
  img.alt = grapheme;
  img.className = 'composer-apple-emoji';
  img.draggable = false;
  img.dataset.raw = grapheme;
  const st = getAppleEmojiStyle(coords, 20);
  img.style.width = String(st.width);
  img.style.height = String(st.height);
  img.style.backgroundPosition = String(st.backgroundPosition);
  img.style.backgroundSize = String(st.backgroundSize);
  return img;
}

function createCustomEmojiNode(
  rawToken: string,
  fallbackEmoji: string,
  docId: string,
  apiClient: MirageApiClient | null
): HTMLImageElement {
  const img = document.createElement('img');
  img.alt = fallbackEmoji;
  img.dataset.raw = rawToken;
  img.draggable = false;
  if (apiClient) {
    img.src = apiClient.getDocumentThumbUrl(docId);
    img.className = 'composer-custom-emoji';
    img.onerror = () => {
      const coords = lookupAppleEmoji(fallbackEmoji);
      if (coords) {
        img.src = TRANSPARENT_PIXEL;
        img.className = 'composer-apple-emoji';
        const st = getAppleEmojiStyle(coords, 20);
        img.style.backgroundPosition = String(st.backgroundPosition);
        img.style.backgroundSize = String(st.backgroundSize);
      }
    };
  } else {
    const coords = lookupAppleEmoji(fallbackEmoji);
    img.src = TRANSPARENT_PIXEL;
    img.className = 'composer-apple-emoji';
    if (coords) {
      const st = getAppleEmojiStyle(coords, 20);
      img.style.backgroundPosition = String(st.backgroundPosition);
      img.style.backgroundSize = String(st.backgroundSize);
    }
  }
  return img;
}

function buildFragmentFromRawText(
  raw: string,
  apiClient: MirageApiClient | null
): DocumentFragment {
  const frag = document.createDocumentFragment();
  if (!raw) return frag;

  const appendPlainWithEmojis = (chunk: string) => {
    const lines = chunk.split('\n');
    lines.forEach((line, lineIdx) => {
      if (lineIdx > 0) {
        frag.appendChild(document.createElement('br'));
      }
      if (!line) return;
      const graphemes = GRAPHEME_SEG
        ? Array.from(GRAPHEME_SEG.segment(line), (s) => s.segment)
        : Array.from(line);
      let buf = '';
      for (const g of graphemes) {
        const img = createAppleEmojiImg(g);
        if (img) {
          if (buf) {
            frag.appendChild(document.createTextNode(buf));
            buf = '';
          }
          frag.appendChild(img);
        } else {
          buf += g;
        }
      }
      if (buf) {
        frag.appendChild(document.createTextNode(buf));
      }
    });
  };

  let last = 0;
  CUSTOM_EMOJI_TOKEN_RE.lastIndex = 0;
  let m: RegExpExecArray | null;
  while ((m = CUSTOM_EMOJI_TOKEN_RE.exec(raw)) !== null) {
    if (m.index > last) {
      appendPlainWithEmojis(raw.slice(last, m.index));
    }
    frag.appendChild(createCustomEmojiNode(m[0], m[1], m[2], apiClient));
    last = m.index + m[0].length;
  }
  if (last < raw.length) {
    appendPlainWithEmojis(raw.slice(last));
  }
  return frag;
}

function serializeEditorNode(root: HTMLElement): string {
  let out = '';
  const walk = (node: Node) => {
    if (node.nodeType === Node.TEXT_NODE) {
      out += (node.textContent || '').replace(/\u200B/g, '');
      return;
    }
    if (node.nodeType !== Node.ELEMENT_NODE) return;
    const el = node as HTMLElement;
    const tag = el.tagName;
    if (tag === 'IMG') {
      const img = el as HTMLImageElement;
      out += img.dataset.raw || img.alt || '';
      return;
    }
    if (tag === 'BR') {
      out += '\n';
      return;
    }
    const isBlock = tag === 'DIV' || tag === 'P';
    if (isBlock && out.length > 0 && !out.endsWith('\n')) {
      out += '\n';
    }
    el.childNodes.forEach(walk);
  };
  root.childNodes.forEach(walk);
  // Strip single trailing browser sentinel <br> when empty
  if (out === '\n') return '';
  return out;
}

export interface RichEmojiComposerHandle {
  focus: () => void;
  insertToken: (raw: string) => void;
}

export interface RichEmojiComposerProps {
  id?: string;
  value: string;
  placeholder: string;
  apiClient: MirageApiClient | null;
  onChange: (nextValue: string) => void;
  onSubmit: () => void;
  onEscape?: () => void;
  onEditLastMessage?: () => void;
}

export const RichEmojiComposer = React.forwardRef<RichEmojiComposerHandle, RichEmojiComposerProps>(
  ({ id, value, placeholder, apiClient, onChange, onSubmit, onEscape, onEditLastMessage }, ref) => {
    const editorRef = useRef<HTMLDivElement | null>(null);
    const lastSerializedRef = useRef<string>('');
    const lastCompositionEndRef = useRef<number | null>(null);
    const savedRangeRef = useRef<Range | null>(null);

    const saveSelection = () => {
      const el = editorRef.current;
      const sel = window.getSelection();
      if (!el || !sel || sel.rangeCount === 0) return;
      const r = sel.getRangeAt(0);
      if (el.contains(r.commonAncestorContainer)) {
        savedRangeRef.current = r.cloneRange();
      }
    };

    const moveCaretToEnd = (el: HTMLElement) => {
      const sel = window.getSelection();
      if (!sel) return;
      const range = document.createRange();
      range.selectNodeContents(el);
      range.collapse(false);
      sel.removeAllRanges();
      sel.addRange(range);
      savedRangeRef.current = range.cloneRange();
    };

    // Sync external value changes (chat switch, clear after send, edit start, draft restore)
    useEffect(() => {
      const el = editorRef.current;
      if (!el) return;
      if (value === lastSerializedRef.current) return;
      el.innerHTML = '';
      if (value) {
        el.appendChild(buildFragmentFromRawText(value, apiClient));
      }
      lastSerializedRef.current = value;
      if (document.activeElement === el) {
        moveCaretToEnd(el);
      }
    }, [value, apiClient]);

    useImperativeHandle(
      ref,
      () => ({
        focus: () => {
          const el = editorRef.current;
          if (!el) return;
          el.focus();
          moveCaretToEnd(el);
        },
        insertToken: (raw: string) => {
          const el = editorRef.current;
          if (!el) {
            onChange(`${value}${raw}`);
            return;
          }
          el.focus();
          const sel = window.getSelection();
          let range: Range | null = null;
          if (sel && sel.rangeCount > 0 && el.contains(sel.getRangeAt(0).commonAncestorContainer)) {
            range = sel.getRangeAt(0);
          } else if (savedRangeRef.current && el.contains(savedRangeRef.current.commonAncestorContainer)) {
            range = savedRangeRef.current.cloneRange();
          } else {
            range = document.createRange();
            range.selectNodeContents(el);
            range.collapse(false);
          }

          range.deleteContents();
          const frag = buildFragmentFromRawText(raw, apiClient);
          const lastChild = frag.lastChild;
          range.insertNode(frag);
          if (lastChild && sel) {
            const after = document.createRange();
            after.setStartAfter(lastChild);
            after.collapse(true);
            sel.removeAllRanges();
            sel.addRange(after);
            savedRangeRef.current = after.cloneRange();
          }
          const next = serializeEditorNode(el);
          lastSerializedRef.current = next;
          onChange(next);
        },
      }),
      [apiClient, onChange, value]
    );

    const handleInput = () => {
      const el = editorRef.current;
      if (!el) return;
      // Convert any freshly typed Unicode emojis into Apple Emoji <img> inline
      const sel = window.getSelection();
      if (sel && sel.rangeCount > 0 && sel.isCollapsed) {
        const anchor = sel.anchorNode;
        if (anchor && anchor.nodeType === Node.TEXT_NODE && anchor.textContent) {
          const txt = anchor.textContent;
          const graphemes = GRAPHEME_SEG
            ? Array.from(GRAPHEME_SEG.segment(txt), (s) => s.segment)
            : Array.from(txt);
          if (graphemes.some((g) => lookupAppleEmoji(g) !== null)) {
            const parent = anchor.parentNode;
            if (parent) {
              const frag = buildFragmentFromRawText(txt, apiClient);
              const lastNode = frag.lastChild;
              parent.replaceChild(frag, anchor);
              if (lastNode) {
                const r = document.createRange();
                r.setStartAfter(lastNode);
                r.collapse(true);
                sel.removeAllRanges();
                sel.addRange(r);
              }
            }
          }
        }
      }

      saveSelection();
      const next = serializeEditorNode(el);
      lastSerializedRef.current = next;
      onChange(next);
    };

    return (
      <div
        id={id}
        ref={editorRef}
        className="td-rich-composer"
        contentEditable
        suppressContentEditableWarning
        role="textbox"
        aria-multiline="true"
        aria-label={placeholder}
        data-placeholder={placeholder}
        data-empty={value.length === 0 ? 'true' : 'false'}
        onInput={handleInput}
        onKeyUp={saveSelection}
        onMouseUp={saveSelection}
        onCompositionEnd={(e) => {
          lastCompositionEndRef.current = e.timeStamp;
        }}
        onPaste={(e) => {
          const cd = e.clipboardData;
          if (!cd) return;
          // Let global file-paste listener handle image/file pastes
          if (cd.files && cd.files.length > 0) return;
          e.preventDefault();
          const plain = cd.getData('text/plain');
          if (!plain) return;
          const el = editorRef.current;
          if (!el) return;
          const sel = window.getSelection();
          const range =
            sel && sel.rangeCount > 0 && el.contains(sel.getRangeAt(0).commonAncestorContainer)
              ? sel.getRangeAt(0)
              : null;
          if (range) {
            range.deleteContents();
            const frag = buildFragmentFromRawText(plain, apiClient);
            const lastChild = frag.lastChild;
            range.insertNode(frag);
            if (lastChild && sel) {
              const after = document.createRange();
              after.setStartAfter(lastChild);
              after.collapse(true);
              sel.removeAllRanges();
              sel.addRange(after);
            }
          } else {
            el.appendChild(buildFragmentFromRawText(plain, apiClient));
          }
          const next = serializeEditorNode(el);
          lastSerializedRef.current = next;
          onChange(next);
        }}
        onDrop={(e) => {
          const dt = e.dataTransfer;
          if (!dt) return;
          if (dt.files && dt.files.length > 0) return;
          e.preventDefault();
          const plain = dt.getData('text/plain');
          if (!plain) return;
          const el = editorRef.current;
          if (!el) return;
          el.appendChild(buildFragmentFromRawText(plain, apiClient));
          const next = serializeEditorNode(el);
          lastSerializedRef.current = next;
          onChange(next);
        }}
        onKeyDown={(e) => {
          // Telegram Desktop formatting shortcuts: Ctrl+B / Ctrl+I / Ctrl+Shift+X / Ctrl+Shift+M / Ctrl+Shift+P
          if ((e.ctrlKey || e.metaKey) && !e.altKey) {
            const code = e.code;
            const k = e.key.toLowerCase();
            let wrap: [string, string] | null = null;
            if ((code === 'KeyB' || k === 'b') && !e.shiftKey) wrap = ['**', '**'];
            else if ((code === 'KeyI' || k === 'i') && !e.shiftKey) wrap = ['__', '__'];
            else if ((code === 'KeyX' || k === 'x') && e.shiftKey) wrap = ['~~', '~~'];
            else if ((code === 'KeyM' || k === 'm') && e.shiftKey) wrap = ['`', '`'];
            else if ((code === 'KeyP' || k === 'p') && e.shiftKey) wrap = ['||', '||'];
            if (wrap) {
              const sel = window.getSelection();
              const el = editorRef.current;
              if (sel && sel.rangeCount > 0 && el && el.contains(sel.anchorNode)) {
                const selectedText = sel.toString();
                if (selectedText.length > 0) {
                  e.preventDefault();
                  const range = sel.getRangeAt(0);
                  range.deleteContents();
                  const node = document.createTextNode(`${wrap[0]}${selectedText}${wrap[1]}`);
                  range.insertNode(node);
                  range.setStartAfter(node);
                  range.collapse(true);
                  sel.removeAllRanges();
                  sel.addRange(range);
                  const next = serializeEditorNode(el);
                  lastSerializedRef.current = next;
                  onChange(next);
                  return;
                }
              }
            }
          }
          if (
            e.key === 'ArrowUp' &&
            !e.shiftKey &&
            !e.ctrlKey &&
            !e.metaKey &&
            !e.altKey &&
            !value &&
            onEditLastMessage
          ) {
            e.preventDefault();
            onEditLastMessage();
            return;
          }
          if (e.key === 'Escape') {
            if (onEscape) {
              e.preventDefault();
              onEscape();
            }
            return;
          }
          if (e.key === 'Enter' && !e.shiftKey) {
            e.preventDefault();
            if (
              e.nativeEvent.isComposing ||
              e.keyCode === 229 ||
              (lastCompositionEndRef.current !== null &&
                Math.abs(e.timeStamp - lastCompositionEndRef.current) < 50)
            ) {
              return;
            }
            onSubmit();
          }
        }}
      />
    );
  }
);
