import { useEffect, useRef, useState } from "react";
import { dismissToast, undo, useApp } from "../app/store";

const DURATION = 5000;

export function Toast() {
  const toast = useApp((s) => s.toast);
  const [paused, setPaused] = useState(false);
  const left = useRef(DURATION);
  const started = useRef(0);

  useEffect(() => {
    left.current = DURATION;
    setPaused(false);
  }, [toast?.id]);

  useEffect(() => {
    if (!toast || paused) return;
    started.current = performance.now();
    const t = window.setTimeout(() => dismissToast(toast.id), left.current);
    return () => {
      window.clearTimeout(t);
      left.current -= performance.now() - started.current;
    };
  }, [toast, paused]);

  if (!toast) return null;
  return (
    <div
      key={toast.id}
      className={`toast${toast.undo ? " has-action" : ""}`}
      role="status"
      onPointerEnter={() => setPaused(true)}
      onPointerLeave={() => setPaused(false)}
      onFocus={() => setPaused(true)}
      onBlur={() => setPaused(false)}
    >
      <span className="toast-text">{toast.text}</span>
      {toast.undo && (
        <button type="button" className="btn btn-small" onClick={undo}>
          Undo
          <span className="keycap">Z</span>
        </button>
      )}
      <span className={`toast-time${paused ? " is-paused" : ""}`} style={{ animationDuration: `${DURATION}ms` }} />
    </div>
  );
}
