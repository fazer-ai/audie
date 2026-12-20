import React from "react";
import type { WordHighlightColor, WordHighlightStyle } from "@/bindings";
import {
  DEFAULT_HIGHLIGHT_COLOR,
  DEFAULT_HIGHLIGHT_STYLE,
  highlightStyleClass,
  highlightVariables,
  type ReadingSurface,
} from "@/lib/reading/highlightStyle";
import type { ActiveWord, TextRange } from "@/lib/reading/timeline";
import "./HighlightedText.css";

/** One run of text that is lit the same way. */
export interface TextPiece {
  /** Start and end in the text, in UTF-16 units. */
  start: number;
  end: number;
  /** Before the sentence being read: dimmed. */
  before: boolean;
  /** Inside the sentence being read. */
  sentence: boolean;
  /** The word being read, with where its timing came from. */
  word: ActiveWord["source"] | null;
}

/**
 * Cuts `length` units of text into runs at the edges of the sentence and
 * the word. With `wordHighlight` off, no run is marked as the word.
 */
export function textPieces(
  length: number,
  sentence: TextRange | null,
  word: ActiveWord | null,
  wordHighlight: boolean,
): TextPiece[] {
  const clamp = (n: number) => Math.min(Math.max(n, 0), length);
  const lit = wordHighlight && word && word.end > word.start ? word : null;
  const edges = new Set<number>([0, length]);
  if (sentence) {
    edges.add(clamp(sentence.start));
    edges.add(clamp(sentence.end));
  }
  if (lit) {
    edges.add(clamp(lit.start));
    edges.add(clamp(lit.end));
  }
  const sorted = [...edges].sort((a, b) => a - b);
  const pieces: TextPiece[] = [];
  for (let i = 0; i + 1 < sorted.length; i++) {
    const start = sorted[i];
    const end = sorted[i + 1];
    if (end <= start) continue;
    pieces.push({
      start,
      end,
      before: sentence !== null && end <= sentence.start,
      sentence:
        sentence !== null && start >= sentence.start && end <= sentence.end,
      word: lit && start >= lit.start && end <= lit.end ? lit.source : null,
    });
  }
  return pieces;
}

/** Class names of a run, shared by every view that lights the text. */
export function pieceClassName(piece: TextPiece): string {
  const names = ["hl-text"];
  if (piece.before) names.push("hl-before");
  if (piece.sentence) names.push("hl-sentence");
  // The timing source stays on `data-source`, but every word looks the
  // same.
  if (piece.word) names.push("hl-word");
  return names.join(" ");
}

export interface HighlightedTextProps {
  /** The segment's display text. */
  text: string;
  sentence: TextRange | null;
  word: ActiveWord | null;
  wordHighlight: boolean;
  /** Underline (the default) or a marker fill behind the word. */
  highlightStyle?: WordHighlightStyle;
  /** Palette color of the word highlight, yellow by default. */
  highlightColor?: WordHighlightColor;
  /** The surface the text sits on, dark (the overlay) by default. */
  surface?: ReadingSurface;
  className?: string;
  /** Called with the UTF-16 offset of the clicked character. */
  onOffsetClick?: (offset: number) => void;
  /** The element of the sentence's first run (or the word's, when lit). */
  anchorRef?: React.Ref<HTMLSpanElement>;
}

/**
 * The display text of a segment with the sentence and word being read lit.
 * Positions are UTF-16 units, which JavaScript slices directly.
 *
 * The sentence has no background of its own: the text before it is
 * dimmed, and the word is the one highlight. `--reading-word-color`, set
 * by each view for its surface, is the text of an underlined word. The word's own colors come from the palette
 * entry of `highlightColor` on `surface`, which this component sets as
 * variables on its root (see `highlightVariables`).
 */
export const HighlightedText: React.FC<HighlightedTextProps> = ({
  text,
  sentence,
  word,
  wordHighlight,
  highlightStyle = DEFAULT_HIGHLIGHT_STYLE,
  highlightColor = DEFAULT_HIGHLIGHT_COLOR,
  surface = "dark",
  className,
  onOffsetClick,
  anchorRef,
}) => {
  const pieces = textPieces(text.length, sentence, word, wordHighlight);
  const anchorIndex = Math.max(
    pieces.findIndex((p) => p.word !== null),
    pieces.findIndex((p) => p.sentence),
  );

  const handleClick = onOffsetClick
    ? (event: React.MouseEvent<HTMLSpanElement>) => {
        const offset = offsetAtPoint(event.clientX, event.clientY);
        if (offset !== null) onOffsetClick(offset);
      }
    : undefined;

  return (
    <span
      className={[className, "hl-root", highlightStyleClass(highlightStyle)]
        .filter(Boolean)
        .join(" ")}
      style={highlightVariables(highlightColor, surface) as React.CSSProperties}
      onClick={handleClick}
    >
      {pieces.map((piece, index) => (
        <span
          key={piece.start}
          ref={index === anchorIndex ? anchorRef : undefined}
          className={pieceClassName(piece)}
          data-start={piece.start}
          data-source={piece.word ?? undefined}
        >
          {text.slice(piece.start, piece.end)}
        </span>
      ))}
    </span>
  );
};

/** UTF-16 offset in the text under a point, through the run it falls in. */
function offsetAtPoint(x: number, y: number): number | null {
  const doc = document as Document & {
    caretPositionFromPoint?: (
      x: number,
      y: number,
    ) => { offsetNode: Node; offset: number } | null;
  };
  let node: Node | null = null;
  let offset = 0;
  if (doc.caretPositionFromPoint) {
    const position = doc.caretPositionFromPoint(x, y);
    if (position) {
      node = position.offsetNode;
      offset = position.offset;
    }
  } else if (document.caretRangeFromPoint) {
    const range = document.caretRangeFromPoint(x, y);
    if (range) {
      node = range.startContainer;
      offset = range.startOffset;
    }
  }
  const run = node?.parentElement?.closest<HTMLElement>("[data-start]");
  if (!run || node?.nodeType !== Node.TEXT_NODE) return null;
  return Number(run.dataset.start) + offset;
}

export default HighlightedText;
