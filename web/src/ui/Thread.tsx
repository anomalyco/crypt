import { useMemo, useState } from "react";
import { openComposer, setOverlay, toggleOriginal, useApp } from "../app/store";
import type { Account, Message, Thread } from "../model/types";
import { Composer } from "./Composer";
import { fileSize, fullDate, inviteWhen, listDate, names } from "./format";
import { HtmlFrame, type FrameMode } from "./HtmlFrame";
import { Icon } from "./Icon";

function PlainText({ text }: { text: string }) {
  const parts = text.split(/(https?:\/\/[^\s]+)/g);
  return (
    <div className="plain">
      {parts.map((p, i) =>
        i % 2 ? (
          <a key={i} href={p} target="_blank" rel="noreferrer noopener">
            {p}
          </a>
        ) : (
          p
        ),
      )}
    </div>
  );
}

function Quoted({ attribution, text }: { attribution: string; text: string }) {
  const [open, setOpen] = useState(false);
  return (
    <div className="quoted">
      <button type="button" className="btn btn-small" aria-expanded={open} onClick={() => setOpen(!open)}>
        {open ? "Hide quoted text" : "Show quoted text"}
      </button>
      {open && (
        <div className="quote">
          <p className="quote-attribution">{attribution}</p>
          <div className="quote-text">{text}</div>
        </div>
      )}
    </div>
  );
}

function Invite({ invite }: { invite: NonNullable<Message["invite"]> }) {
  const [answer, setAnswer] = useState<string | null>(null);
  return (
    <div className="invite">
      <div className="invite-title">
        <Icon name="calendar" />
        <span>{invite.title}</span>
      </div>
      <div className="invite-when">
        {inviteWhen(invite.start, invite.end)} · {invite.location}
      </div>
      <div className="invite-actions">
        {["Accept", "Maybe", "Decline"].map((label) => (
          <button
            key={label}
            type="button"
            className={`btn btn-small${answer === label ? " is-pressed" : ""}`}
            aria-pressed={answer === label}
            onClick={() => setAnswer(label)}
          >
            {answer === label && <Icon name="check" small />}
            {label}
          </button>
        ))}
      </div>
    </div>
  );
}

function MessageCard({
  message,
  account,
  mine,
  dark,
  original,
  threadId,
}: {
  message: Message;
  account: Account;
  mine: Set<string>;
  dark: boolean;
  original: boolean;
  threadId: string;
}) {
  const m = message;
  const recipients = names(m.to, mine);
  const html = m.body.kind === "html";
  const mode: FrameMode = !dark ? "light" : original ? "original" : "adapted";
  return (
    <section className="card msg" aria-label={`Message from ${m.from.name}`}>
      <header className="msg-head">
        <div className="msg-from">
          <span className="msg-sender">{mine.has(m.from.email) ? "Me" : m.from.name}</span>
          <span className="msg-address">{m.from.email}</span>
        </div>
        <div className="msg-when">
          <span className="tile" style={{ background: account.mark }} title={account.name}>
            {account.name[0]}
          </span>
          <time dateTime={new Date(m.date).toISOString()}>{fullDate(m.date)}</time>
        </div>
        <div className="msg-to">
          To {recipients}
          {m.cc.length > 0 && `, cc ${names(m.cc, mine)}`}
        </div>
        <div className="msg-actions">
          <button type="button" className="btn btn-small act-reply" onClick={() => openComposer(threadId, "reply")} aria-label="Reply">
            <Icon name="reply" small />
            <span className="btn-label">Reply</span>
          </button>
          <button type="button" className="btn btn-small act-reply-all" onClick={() => openComposer(threadId, "replyAll")} aria-label="Reply all">
            <Icon name="reply-all" small />
            <span className="btn-label">Reply all</span>
          </button>
          <button type="button" className="btn btn-small act-forward" onClick={() => openComposer(threadId, "forward")} aria-label="Forward">
            <Icon name="forward" small />
            <span className="btn-label">Forward</span>
          </button>
          {html && dark && (
            <button type="button" className="btn btn-small act-original" aria-pressed={original} onClick={() => toggleOriginal(m.from.email)}>
              <Icon name="eye" small />
              <span className="btn-label">{original ? "Show adapted" : "Show original"}</span>
            </button>
          )}
          <button type="button" className="btn btn-small act-more" onClick={() => setOverlay("command")} aria-label="More">
            <Icon name="more" small />
            <span className="btn-label">More</span>
          </button>
        </div>
      </header>
      {m.invite && <Invite invite={m.invite} />}
      {m.body.kind === "plain" ? (
        <div className="msg-body">
          <PlainText text={m.body.text} />
        </div>
      ) : (
        <HtmlFrame id={m.id} html={m.body.html} mode={mode} title={`Message from ${m.from.name}`} />
      )}
      {m.quoted && (
        <div className="msg-body msg-after">
          <Quoted attribution={m.quoted.attribution} text={m.quoted.text} />
        </div>
      )}
      {m.attachments.length > 0 && (
        <div className="msg-files">
          {m.attachments.map((a) => (
            <span className="chip file-chip" key={a.id}>
              <Icon name="paperclip" small />
              {a.name}
              <span className="file-size">{fileSize(a.size)}</span>
            </span>
          ))}
        </div>
      )}
    </section>
  );
}

export function ThreadView({ thread, dark }: { thread: Thread; dark: boolean }) {
  const index = useApp((s) => s.index);
  const original = useApp((s) => s.prefs.original);
  const composer = useApp((s) => s.composer);
  const now = useApp((s) => s.now);
  const account = index.accountById.get(thread.accountId)!;
  const mine = useMemo(() => new Set(index.data.accounts.map((a) => a.address)), [index]);
  const last = thread.messages[thread.messages.length - 1]!;
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set([last.id]));
  const chips = index.chips(thread, { kind: "inboxes" });

  return (
    <article className="thread" aria-labelledby={`title-${thread.id}`}>
      <h2 className="thread-title" id={`title-${thread.id}`}>
        {thread.subject}
      </h2>
      <div className="thread-meta">
        <span className="tile" style={{ background: account.mark }}>
          {account.name[0]}
        </span>
        <span>{account.name}</span>
        {chips.map((c) => (
          <span className="chip" key={c.id}>
            {c.color && <span className="chip-swatch" style={{ background: c.color }} />}
            {c.name}
          </span>
        ))}
      </div>
      <div className="thread-messages">
        {thread.messages.map((m) =>
          expanded.has(m.id) ? (
            <MessageCard
              key={m.id}
              message={m}
              account={account}
              mine={mine}
              dark={dark}
              original={original.includes(m.from.email)}
              threadId={thread.id}
            />
          ) : (
            <button
              key={m.id}
              type="button"
              className="card msg-collapsed"
              aria-expanded="false"
              onClick={() => setExpanded(new Set([...expanded, m.id]))}
            >
              <span className="msg-collapsed-sender">{mine.has(m.from.email) ? "Me" : m.from.name}</span>
              <span className="msg-collapsed-preview">{m.preview}</span>
              <time className="msg-collapsed-date">{listDate(m.date, now)}</time>
            </button>
          ),
        )}
      </div>
      {composer?.thread === thread.id && <Composer key={composer.mode} thread={thread} mode={composer.mode} />}
    </article>
  );
}
