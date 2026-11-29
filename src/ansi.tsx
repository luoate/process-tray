import React from "react";

const ANSI_COLORS: Record<number, string> = {
  30: "#334155",
  31: "#dc2626",
  32: "#16a34a",
  33: "#ca8a04",
  34: "#2563eb",
  35: "#9333ea",
  36: "#0891b2",
  37: "#475569",
  90: "#64748b",
  91: "#ef4444",
  92: "#22c55e",
  93: "#d97706",
  94: "#3b82f6",
  95: "#a855f7",
  96: "#06b6d4",
  97: "#0f172a",
};

export function renderAnsiText(text: string): React.ReactNode {
  // eslint-disable-next-line no-control-regex
  const regex = /\x1b\[([0-9;]*)m/g;
  const parts: React.ReactNode[] = [];
  let lastIndex = 0;
  let currentColor: string | undefined;
  let bold = false;
  let match: RegExpExecArray | null;
  let key = 0;

  while ((match = regex.exec(text)) !== null) {
    if (match.index > lastIndex) {
      const chunk = text.slice(lastIndex, match.index);
      parts.push(
        <span
          key={key++}
          style={{
            color: currentColor,
            fontWeight: bold ? 600 : undefined,
          }}
        >
          {chunk}
        </span>
      );
    }

    const codes = match[1]
      .split(";")
      .filter(Boolean)
      .map((n) => parseInt(n, 10));

    if (codes.length === 0) {
      currentColor = undefined;
      bold = false;
    } else {
      for (const code of codes) {
        if (code === 0) {
          currentColor = undefined;
          bold = false;
        } else if (code === 1) {
          bold = true;
        } else if (code === 22) {
          bold = false;
        } else if (code === 39) {
          currentColor = undefined;
        } else if (ANSI_COLORS[code]) {
          currentColor = ANSI_COLORS[code];
        }
      }
    }

    lastIndex = regex.lastIndex;
  }

  if (lastIndex < text.length) {
    const tail = text.slice(lastIndex);
    parts.push(
      <span
        key={key++}
        style={{
          color: currentColor,
          fontWeight: bold ? 600 : undefined,
        }}
      >
        {tail}
      </span>
    );
  }

  return parts.length > 0 ? parts : text;
}
