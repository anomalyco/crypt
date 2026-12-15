import { useMemo, useState } from "react";
import { setScope, useApp } from "../app/store";
import { scopeKey, type Scope } from "../model/mailbox";
import type { Mailbox } from "../model/types";
import { Icon, type IconName } from "./Icon";

function NavItem({
  scope,
  current,
  icon,
  label,
  count,
  swatch,
  depth,
}: {
  scope: Scope;
  current: boolean;
  icon: IconName;
  label: string;
  count: number;
  swatch?: string | undefined;
  depth: number;
}) {
  return (
    <button
      type="button"
      className={`nav-item${current ? " is-current" : ""}${depth ? " is-nested" : ""}`}
      aria-current={current ? "true" : undefined}
      onClick={() => setScope(scope)}
    >
      <Icon name={icon} small />
      <span className="nav-label">{label}</span>
      {swatch && <span className="chip-swatch" style={{ background: swatch }} />}
      {count > 0 && <span className="nav-count">{count}</span>}
    </button>
  );
}

function iconFor(box: Mailbox, labels: boolean): IconName {
  if (box.role === "inbox") return "tray";
  if (box.role === "archive") return "archive";
  if (box.role === "trash") return "trash";
  return labels ? "tag" : "folder";
}

export function Navigator() {
  const index = useApp((s) => s.index);
  const threads = useApp((s) => s.threads);
  const scope = useApp((s) => s.route.scope);
  const [closed, setClosed] = useState<Record<string, boolean>>({});
  const current = scopeKey(scope);

  const counts = useMemo(() => {
    const out = new Map<string, number>();
    const bump = (k: string) => out.set(k, (out.get(k) ?? 0) + 1);
    for (const t of threads) {
      if (!t.unread) continue;
      if (index.inInbox(t)) bump("inboxes");
      for (const id of t.mailboxIds) {
        const role = index.role(id);
        if (role === "inbox" || role === "custom") bump(id);
      }
    }
    return out;
  }, [threads, index]);

  return (
    <nav className="nav-scroll" aria-label="Mailboxes">
      <div className="nav-group">
        <NavItem scope={{ kind: "inboxes" }} current={current === "inboxes"} icon="tray" label="All inboxes" count={counts.get("inboxes") ?? 0} depth={0} />
        <NavItem scope={{ kind: "starred" }} current={current === "starred"} icon="star" label="Starred" count={0} depth={0} />
      </div>
      {index.data.accounts.map((account) => {
        const isClosed = closed[account.id] ?? false;
        const boxes = index.data.mailboxes.filter((m) => m.accountId === account.id);
        return (
          <div className="nav-group" key={account.id}>
            <button
              type="button"
              className="nav-account"
              aria-expanded={!isClosed}
              onClick={() => setClosed((c) => ({ ...c, [account.id]: !isClosed }))}
            >
              <span className={`nav-chevron${isClosed ? "" : " is-open"}`}>
                <Icon name="chevron-right" small />
              </span>
              <span className="tile" style={{ background: account.mark }}>
                {account.name[0]}
              </span>
              <span className="nav-label">{account.name}</span>
            </button>
            {!isClosed &&
              boxes.map((box) => (
                <NavItem
                  key={box.id}
                  scope={{ kind: "mailbox", id: box.id }}
                  current={current === box.id}
                  icon={iconFor(box, account.filing === "labels")}
                  label={box.name}
                  count={counts.get(box.id) ?? 0}
                  swatch={box.color}
                  depth={1}
                />
              ))}
          </div>
        );
      })}
    </nav>
  );
}
