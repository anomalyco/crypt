import { memo } from "react";
import type { Account, Mailbox, Thread } from "../model/types";
import type { Density, RowTemplate, SectionSpec } from "../model/views";
import { listDate, participants } from "./format";
import { Icon } from "./Icon";

const cx = (...names: Array<string | false | null | undefined>) => names.filter(Boolean).join(" ");

/** How many label chips a density shows before collapsing to "+n". */
function visibleChips(density: Density): number {
  return density === "compact" ? 0 : 2;
}

function Chips({ chips, density }: { chips: Mailbox[]; density: Density }) {
  if (chips.length === 0) return null;
  const limit = visibleChips(density);
  const shown = chips.slice(0, limit);
  const rest = chips.length - shown.length;
  return (
    <>
      {shown.map((c) => (
        <span className="chip" key={c.id}>
          {c.color && <span className="chip-swatch" style={{ background: c.color }} />}
          {c.name}
        </span>
      ))}
      {rest > 0 && <span className="chip">+{rest}</span>}
    </>
  );
}

function Tile({ account }: { account: Account }) {
  return (
    <span className="tile" style={{ background: account.mark }} title={account.name}>
      {account.name[0]}
    </span>
  );
}

function StarButton({ starred }: { starred: boolean }) {
  return (
    <button
      type="button"
      className={cx("row-star", starred && "is-on")}
      data-action="star"
      tabIndex={-1}
      aria-label={starred ? "Unstar" : "Star"}
      aria-pressed={starred}
    >
      <Icon name={starred ? "star-fill" : "star"} small />
    </button>
  );
}

export interface ThreadRowProps {
  thread: Thread;
  template: RowTemplate;
  density: Density;
  selected: boolean;
  account: Account | null;
  chips: Mailbox[];
  draft: boolean;
  mine: Set<string>;
  now: number;
}

export const ThreadRow = memo(function ThreadRow(p: ThreadRowProps) {
  const t = p.thread;
  const who = participants(t, p.mine);
  const last = t.messages[t.messages.length - 1]!;
  const date = listDate(t.lastDate, p.now);
  const subject = (
    <span className="row-secondary">
      {p.draft && (
        <span className="row-draft">
          <Icon name="pencil" small />
          Draft
        </span>
      )}
      {t.subject}
    </span>
  );
  const sender = (
    <span className="row-primary">
      <span className="row-name">{who.label}</span>
      {who.count > 1 && <span className="row-count">{who.count}</span>}
    </span>
  );
  const clip = t.hasAttachments ? (
    <span className="row-glyph" title="Has attachments">
      <Icon name="paperclip" small />
    </span>
  ) : null;
  const tile = p.account ? <Tile account={p.account} /> : null;
  const time = <time className="row-date">{date}</time>;
  const lead = <span className="row-lead">{t.unread && <span className="dot" />}</span>;
  const label = `${t.unread ? "Unread, " : ""}${t.starred ? "starred, " : ""}${who.label}, ${t.subject}, ${date}`;
  const classes = cx("row", `t${p.template}`, t.unread && "is-unread", p.selected && "is-selected");

  if (p.template === 1) {
    return (
      <div className={classes} role="option" id={`row-${t.id}`} aria-selected={p.selected} aria-label={label}>
        {lead}
        {sender}
        <span className="row-oneline">
          {subject}
          <span className="row-tertiary">{last.preview}</span>
        </span>
        <span className="row-trail">
          <Chips chips={p.chips} density={p.density} />
          {clip}
          <StarButton starred={t.starred} />
          {tile}
          {time}
        </span>
      </div>
    );
  }

  const files = p.density === "roomy" && p.template === 3 ? t.messages.flatMap((m) => m.attachments).slice(0, 2) : [];
  return (
    <div className={classes} role="option" id={`row-${t.id}`} aria-selected={p.selected} aria-label={label}>
      {lead}
      <div className="row-body">
        <div className="row-line">
          {sender}
          <span className="row-trail">
            {tile}
            {time}
          </span>
        </div>
        <div className="row-line">
          {subject}
          <span className="row-trail">
            <Chips chips={p.chips} density={p.density} />
            {clip}
            <StarButton starred={t.starred} />
          </span>
        </div>
        {p.template === 3 && (
          <div className="row-line">
            <span className="row-tertiary">{last.preview}</span>
            {files.length > 0 && (
              <span className="row-trail">
                {files.map((f) => (
                  <span className="chip" key={f.id}>
                    {f.name}
                  </span>
                ))}
              </span>
            )}
          </div>
        )}
      </div>
    </div>
  );
});

export interface StackRowProps {
  section: SectionSpec;
  threads: Thread[];
  unread: number;
  template: RowTemplate;
  selected: boolean;
}

function senders(threads: Thread[]): string {
  const out: string[] = [];
  for (const t of threads) {
    const name = t.messages[t.messages.length - 1]!.from.name;
    if (!out.includes(name)) out.push(name);
    if (out.length === 3) break;
  }
  return out.join(", ");
}

export const StackRow = memo(function StackRow(p: StackRowProps) {
  const unread = p.unread > 0;
  const count = (
    <span className="row-trail">
      <button type="button" className="btn btn-small row-hover-action" data-action="archive-stack" tabIndex={-1}>
        Archive all
      </button>
      {unread && <span className="dot dot-inline" />}
      <span className="row-date">{unread ? p.unread : p.threads.length}</span>
    </span>
  );
  const label = `${p.section.name}, ${p.threads.length} conversations${unread ? `, ${p.unread} unread` : ""}`;
  const classes = cx("row", "stack", `t${p.template}`, unread && "is-unread", p.selected && "is-selected");
  const lead = (
    <span className="row-lead">
      <Icon name="tray" small />
    </span>
  );
  const who = senders(p.threads);
  if (p.template === 1) {
    return (
      <div className={classes} role="option" id={`row-stack-${p.section.id}`} aria-selected={p.selected} aria-label={label}>
        {lead}
        <span className="row-primary">{p.section.name}</span>
        <span className="row-oneline">
          <span className="row-tertiary">{who}</span>
        </span>
        {count}
      </div>
    );
  }
  return (
    <div className={classes} role="option" id={`row-stack-${p.section.id}`} aria-selected={p.selected} aria-label={label}>
      {lead}
      <div className="row-body">
        <div className="row-line">
          <span className="row-primary">{p.section.name}</span>
          {count}
        </div>
        <div className="row-line">
          <span className="row-tertiary">{who}</span>
        </div>
        {p.template === 3 && (
          <div className="row-line">
            <span className="row-tertiary">{p.threads[0]?.subject}</span>
          </div>
        )}
      </div>
    </div>
  );
});
