import { setOverlay } from "../app/store";
import { modKey } from "./format";
import { Icon } from "./Icon";

/** Search and Settings, shown in whichever bar is on screen. */
export function GlobalButtons() {
  return (
    <div className="bar-end">
      <button type="button" className="btn btn-quiet" onClick={() => setOverlay("command")} aria-label="Search and commands">
        <Icon name="search" />
        <span className="btn-label">Search</span>
        <span className="keycap btn-label">{modKey}K</span>
      </button>
      <button
        type="button"
        className="btn btn-quiet settings-trigger"
        aria-label="Settings"
        aria-haspopup="dialog"
        onClick={() => setOverlay("settings")}
      >
        <Icon name="settings" />
        <span className="btn-label">Settings</span>
      </button>
    </div>
  );
}
