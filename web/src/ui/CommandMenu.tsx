import { useEffect, useMemo, useRef, useState } from "react";
import { buildCommands, type Command } from "../app/commands";
import { getState, openThread, setOverlay, useApp } from "../app/store";
import type { Thread } from "../model/types";
import { listDate, participants } from "./format";
import { Icon } from "./Icon";

type Entry = { kind: "command"; command: Command } | { kind: "thread"; thread: Thread };

const groupOrder = ["Conversation", "Move", "Go to", "Layout", "Density", "Appearance", "Settings", "Mail"];

export function CommandMenu() {
  const open = useApp((s) => s.overlay === "command");
  const ref = useRef<HTMLDialogElement>(null);
  const returnFocus = useRef<HTMLElement | null>(null);

  useEffect(() => {
    const dialog = ref.current;
    if (!dialog) return;
    if (open && !dialog.open) {
      returnFocus.current = document.activeElement as HTMLElement | null;
      dialog.showModal();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  }, [open]);

  return (
    <dialog
      ref={ref}
      className="cmd"
      aria-label="Commands"
      onCancel={(e) => {
        e.preventDefault();
        setOverlay("none");
      }}
      onClose={() => {
        if (getState().overlay === "command") setOverlay("none");
        const back = returnFocus.current;
        if (back && back.isConnected && getState().overlay === "none") back.focus({ preventScroll: true });
      }}
      onClick={(e) => {
        if (e.target === e.currentTarget) setOverlay("none");
      }}
    >
      {open && <CommandBody readerFocused={!!returnFocus.current?.closest(".pane-reader")} />}
    </dialog>
  );
}

function CommandBody({ readerFocused }: { readerFocused: boolean }) {
  const state = useApp((s) => s);
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const listRef = useRef<HTMLDivElement>(null);
  const commands = useMemo(() => buildCommands(state, readerFocused), [state, readerFocused]);

  const entries = useMemo(() => {
    const q = query.trim().toLowerCase();
    const cmds = commands.filter((c) => !q || `${c.group} ${c.label}`.toLowerCase().includes(q));
    const out: Entry[] = cmds.map((command) => ({ kind: "command", command }));
    if (q.length >= 2) {
      const hits = state.threads
        .filter((t) => !state.index.inTrash(t))
        .filter((t) => {
          const last = t.messages[t.messages.length - 1]!;
          return `${t.subject} ${last.from.name} ${last.preview}`.toLowerCase().includes(q);
        })
        .slice(0, 8);
      out.push(...hits.map((thread) => ({ kind: "thread" as const, thread })));
    }
    out.sort((a, b) => groupOrder.indexOf(groupOf(a)) - groupOrder.indexOf(groupOf(b)));
    return out;
  }, [commands, query, state.threads, state.index]);

  useEffect(() => setActive(0), [query]);
  useEffect(() => {
    listRef.current?.querySelector<HTMLElement>(`#cmd-${active}`)?.scrollIntoView({ block: "nearest" });
  }, [active]);

  const run = (entry: Entry | undefined) => {
    if (!entry) return;
    setOverlay("none");
    if (entry.kind === "command") entry.command.run();
    else openThread(entry.thread.id);
  };

  let lastGroup = "";
  return (
    <div className="cmd-body">
      <div className="cmd-search">
        <Icon name="search" />
        <input
          autoFocus
          role="combobox"
          aria-expanded="true"
          aria-controls="cmd-list"
          aria-activedescendant={entries.length ? `cmd-${active}` : undefined}
          aria-label="Search mail and commands"
          placeholder="Search mail and commands"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") {
              e.preventDefault();
              setActive((a) => Math.min(entries.length - 1, a + 1));
            } else if (e.key === "ArrowUp") {
              e.preventDefault();
              setActive((a) => Math.max(0, a - 1));
            } else if (e.key === "Enter") {
              e.preventDefault();
              run(entries[active]);
            }
          }}
        />
      </div>
      <div className="cmd-list" id="cmd-list" role="listbox" aria-label="Results" ref={listRef}>
        {entries.length === 0 && <p className="cmd-empty">No results</p>}
        {entries.map((entry, i) => {
          const group = groupOf(entry);
          const heading = group !== lastGroup ? group : null;
          lastGroup = group;
          return (
            <div key={entry.kind === "command" ? entry.command.id : entry.thread.id} role="presentation">
              {heading && (
                <div className="cmd-group" role="presentation">
                  {heading}
                </div>
              )}
              <div
                id={`cmd-${i}`}
                role="option"
                aria-selected={i === active}
                aria-checked={entry.kind === "command" && entry.command.checked !== undefined ? entry.command.checked : undefined}
                className={`cmd-item${i === active ? " is-active" : ""}`}
                onPointerMove={() => i !== active && setActive(i)}
                onClick={() => run(entry)}
              >
                {entry.kind === "command" ? (
                  <>
                    <span className="cmd-check">{entry.command.checked && <Icon name="check" small />}</span>
                    <span className="cmd-label">{entry.command.label}</span>
                    {entry.command.keys && (
                      <span className="cmd-keys">
                        {entry.command.keys.map((k) => (
                          <span className="keycap" key={k}>
                            {k}
                          </span>
                        ))}
                      </span>
                    )}
                  </>
                ) : (
                  <ThreadEntry thread={entry.thread} />
                )}
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}

function ThreadEntry({ thread }: { thread: Thread }) {
  const index = useApp((s) => s.index);
  const now = useApp((s) => s.now);
  const account = index.accountById.get(thread.accountId)!;
  const mine = useMemo(() => new Set(index.data.accounts.map((a) => a.address)), [index]);
  return (
    <>
      <span className="cmd-check">{thread.unread && <span className="dot" />}</span>
      <span className="cmd-label">
        <span className="cmd-sender">{participants(thread, mine).label}</span>
        <span className="cmd-subject">{thread.subject}</span>
      </span>
      <span className="tile" style={{ background: account.mark }}>
        {account.name[0]}
      </span>
      <span className="cmd-date">{listDate(thread.lastDate, now)}</span>
    </>
  );
}

function groupOf(e: Entry): string {
  return e.kind === "command" ? e.command.group : "Mail";
}
