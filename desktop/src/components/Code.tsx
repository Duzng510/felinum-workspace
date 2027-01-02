import { Fragment } from "react";
import type { ReactNode } from "react";

export type Lang = "yml" | "rust" | "toml" | "js" | "md" | "json";

type Spec = { re: RegExp; cls: string[] };

const HL: Record<Lang, Spec> = {
  yml: {
    re: /(#[^\n]*)|("[^"\n]*")|\b(name|on|jobs|runs-on|steps|uses|with|if-no-files-found|retention-days|if|run|push|branches|pull_request)\b(?=\s*:)|(:)|(-?\d+)/g,
    cls: ["com", "str", "attr", "kw", "num"],
  },
  rust: {
    re: /(\/\/[^\n]*)|("(?:[^"\\\n]|\\.)*")|\b(pub|fn|let|mut|if|else|return|struct|enum|impl|use|mod|match|const|type|Result|Ok|Err|Option|Some|None|self|Self|bool|usize|u8|u32|u64|str|String|Vec)\b|\b([A-Z][A-Za-z0-9_]+)\b|\b(\d+)\b|([a-z_][A-Za-z0-9_]*)(?=\s*\()/g,
    cls: ["com", "str", "kw", "typ", "num", "fn"],
  },
  toml: {
    re: /(#[^\n]*)|("[^"\n]*")|^\s*(\[[^\]]+\])|\b([A-Za-z0-9_-]+)(?=\s*=)|\b(true|false)\b/gm,
    cls: ["com", "str", "typ", "attr", "kw"],
  },
  js: {
    re: /(\/\/[^\n]*)|("(?:[^"\\\n]|\\.)*"|'[^'\n]*'|`[^`\n]*`)|\b(import|export|default|from|const|let|function|return|if|else|interface|type|new|async|await)\b|\b(\d+)\b|([a-zA-Z_][A-Za-z0-9_]*)(?=\s*\()/g,
    cls: ["com", "str", "kw", "num", "fn"],
  },
  md: { re: /^(#{1,3}[^\n]*)|(`[^`\n]+`)|(\*\*[^*\n]+\*\*)/gm, cls: ["fn", "str", "kw"] },
  json: {
    re: /("(?:[^"\\]|\\.)*")(?=\s*:)|("(?:[^"\\]|\\.)*")|\b(true|false|null)\b|(-?\d+)/g,
    cls: ["attr", "str", "kw", "num"],
  },
};

export function langOf(path: string): Lang {
  if (/\.ya?ml$/i.test(path)) {
    return "yml";
  }
  if (/\.rs$/i.test(path)) {
    return "rust";
  }
  if (/\.toml$/i.test(path)) {
    return "toml";
  }
  if (/\.(m?js|ts|tsx|astro)$/i.test(path)) {
    return "js";
  }
  if (/\.md$/i.test(path)) {
    return "md";
  }
  if (/\.(json|ndjson)$/i.test(path)) {
    return "json";
  }
  return "rust";
}

/// Token spans for one source line. The palette comes from the pinned `--color-tk-*` tokens, so a
/// theme flip restates the highlighter without touching this component.
export function Hl({ src, lang = "rust" }: { src: string; lang?: Lang }): ReactNode {
  const spec = HL[lang] ?? HL.rust;
  const re = new RegExp(spec.re.source, spec.re.flags);
  const out: ReactNode[] = [];
  let last = 0;
  let key = 0;
  for (let match = re.exec(src); match !== null; match = re.exec(src)) {
    if (match.index > last) {
      out.push(<Fragment key={key++}>{src.slice(last, match.index)}</Fragment>);
    }
    let kind = "kw";
    for (let group = 1; group < match.length; group += 1) {
      if (match[group] !== undefined) {
        kind = spec.cls[group - 1];
        break;
      }
    }
    out.push(
      <span key={key++} className={`tk-${kind}`}>
        {match[0]}
      </span>,
    );
    last = match.index + match[0].length;
    if (match[0] === "") {
      re.lastIndex += 1;
    }
  }
  if (last < src.length) {
    out.push(<Fragment key={key++}>{src.slice(last)}</Fragment>);
  }
  return <>{out}</>;
}

const INLINE =
  /\*\*([^*]+)\*\*|`([a-zA-Z0-9_.\-/]+\.(?:yml|yaml|rs|toml|md|ts|tsx|mjs|json)|\.env)`|`([^`]+)`|@(felinum|opencode|codex|kilo)\b/g;

/// The chat text formatters from the prototype: bold, file pills that open the drawer, inline code and
/// @mentions. It is a parser over the message string, so a streamed delta re-renders the same way.
export function RichText({
  text,
  onOpenFile,
}: {
  text: string;
  onOpenFile?: (path: string) => void;
}): ReactNode {
  const re = new RegExp(INLINE.source, "g");
  const out: ReactNode[] = [];
  let last = 0;
  let key = 0;
  for (let match = re.exec(text); match !== null; match = re.exec(text)) {
    if (match.index > last) {
      out.push(<Fragment key={key++}>{text.slice(last, match.index)}</Fragment>);
    }
    const [, bold, file, code, mention] = match;
    if (bold !== undefined) {
      out.push(
        <strong key={key++} className="font-semibold">
          {bold}
        </strong>,
      );
    } else if (file !== undefined) {
      out.push(
        <button
          key={key++}
          type="button"
          className="file-link"
          onClick={() => onOpenFile?.(file)}
        >
          {file}
        </button>,
      );
    } else if (code !== undefined) {
      out.push(
        <code
          key={key++}
          className="mono rounded border border-line bg-surface2 px-1.5 py-px text-[12.5px]"
        >
          {code}
        </code>,
      );
    } else if (mention !== undefined) {
      out.push(
        <span key={key++} className="rounded bg-accent-soft px-1 py-px font-medium text-accent">
          @{mention}
        </span>,
      );
    }
    last = match.index + match[0].length;
  }
  if (last < text.length) {
    out.push(<Fragment key={key++}>{text.slice(last)}</Fragment>);
  }
  return <>{out}</>;
}

export function fmtBytes(n: number): string {
  return n < 1024 ? `${n} B` : `${(n / 1024).toFixed(1)} KB`;
}

export function byteLength(text: string): number {
  return new TextEncoder().encode(text).length;
}
