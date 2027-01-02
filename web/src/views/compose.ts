import type { Actions } from "../actions"
import { el, enterSymbol, keycaps, modSymbol, shiftSymbol } from "../dom"
import { isAccountGoogle } from "../format"
import { icon } from "../icons"
import type { AppState } from "../types"

export function canPickFrom(state: AppState, accountId: string, currentFrom: string): boolean {
  const acct = state.dir?.accounts.find((a) => a.info.id === accountId)
  if (!acct) return false
  const verified = acct.identities.filter((i) => i.verified)
  const hasAliases = !isAccountGoogle(acct.info.kind)
  if (verified.length > 1 || acct.sender_aliases.length > 0 || hasAliases) return true
  return verified.length > 0 && verified[0].address.toLowerCase() !== currentFrom.toLowerCase()
}

export function renderCompose(state: AppState, actions: Actions): HTMLElement {
  const c = state.compose!
  const acct = state.dir?.accounts.find((a) => a.info.id === c.draft.account)
  const canSend = acct ? acct.rights.can_send : true
  const pickable = canPickFrom(state, c.draft.account, c.from)

  const handleComposeKey = (ev: KeyboardEvent) => {
    const mod = ev.metaKey || ev.ctrlKey
    if (mod && ev.key === "Enter") {
      ev.preventDefault()
      ev.stopPropagation()
      if (ev.repeat) return
      if (canSend) void actions.sendCompose()
      else void actions.saveCompose(false)
    } else if (mod && ev.shiftKey && ev.key.toLowerCase() === "f") {
      ev.preventDefault()
      if (pickable) actions.openPalette({ kind: "fromDraft", account: c.draft.account })
    } else if (mod && ev.key.toLowerCase() === "s") {
      ev.preventDefault()
      void actions.saveCompose(false)
    }
  }

  const toInput = el("input", {
    class: "compose-input",
    type: "text",
    value: c.toText,
    "aria-label": "To",
    autocomplete: "off",
    spellcheck: "false",
    disabled: c.sending,
    onInput: () => actions.updateComposeField("toText", toInput.value),
    onKeydown: handleComposeKey,
  })

  const ccInput = el("input", {
    class: "compose-input",
    type: "text",
    value: c.ccText,
    "aria-label": "Cc",
    autocomplete: "off",
    spellcheck: "false",
    disabled: c.sending,
    onInput: () => actions.updateComposeField("ccText", ccInput.value),
    onKeydown: handleComposeKey,
  })

  const bccInput = el("input", {
    class: "compose-input",
    type: "text",
    value: c.bccText,
    "aria-label": "Bcc",
    autocomplete: "off",
    spellcheck: "false",
    disabled: c.sending,
    onInput: () => actions.updateComposeField("bccText", bccInput.value),
    onKeydown: handleComposeKey,
  })

  const fromBtn = el(
    "button",
    {
      class: `compose-from-btn${pickable ? " is-pickable" : ""}`,
      type: "button",
      disabled: c.sending || !pickable,
      title: pickable ? `Change From (${shiftSymbol()}${modSymbol()}F)` : undefined,
      onClick: () => {
        if (pickable) actions.openPalette({ kind: "fromDraft", account: c.draft.account })
      },
    },
    el("span", { class: "compose-from-text" }, c.from || acct?.info.address || ""),
    pickable ? icon("chevronDown", 13) : null,
  )

  const subjectInput = el("input", {
    class: "compose-subject",
    type: "text",
    value: c.subject,
    placeholder: "Subject",
    "aria-label": "Subject",
    disabled: c.sending,
    onInput: () => actions.updateComposeField("subject", subjectInput.value),
    onKeydown: handleComposeKey,
  })

  const bodyArea = el("textarea", {
    class: "compose-textarea",
    placeholder: "Write your message",
    "aria-label": "Message body",
    disabled: c.sending,
    onInput: () => actions.updateComposeField("body", bodyArea.value),
    onKeydown: handleComposeKey,
  })
  bodyArea.value = c.body

  const fields = el(
    "div",
    { class: "compose-fields" },
    el(
      "div",
      { class: "compose-row" },
      el("span", { class: "compose-label" }, "To"),
      toInput,
    ),
    el(
      "div",
      { class: "compose-row" },
      el("span", { class: "compose-label" }, "Cc"),
      ccInput,
      !c.bccOpen
        ? el(
            "button",
            {
              class: "compose-bcc-btn",
              type: "button",
              onClick: () => actions.toggleComposeBcc(),
            },
            "Bcc",
          )
        : null,
    ),
    c.bccOpen
      ? el(
          "div",
          { class: "compose-row" },
          el("span", { class: "compose-label" }, "Bcc"),
          bccInput,
        )
      : null,
    el(
      "div",
      { class: "compose-row" },
      el("span", { class: "compose-label" }, "From"),
      fromBtn,
    ),
  )

  const statusText = c.sending
    ? "Sending…"
    : c.saving
      ? "Saving…"
      : c.dirty
        ? "Unsaved"
        : c.status || "Saved"

  const footerLeft = el("div", { class: "compose-footer-left" })
  if (canSend) {
    footerLeft.appendChild(
      el(
        "button",
        {
          class: "key-btn is-primary",
          type: "button",
          dataset: { composeAction: "send" },
          disabled: c.sending || c.saving,
          onClick: () => void actions.sendCompose(),
        },
        c.sending ? "Sending…" : "Send",
      ),
    )
    footerLeft.appendChild(keycaps([modSymbol(), enterSymbol()]))
    footerLeft.appendChild(
      el(
        "button",
        {
          class: "key-btn",
          type: "button",
          dataset: { composeAction: "save" },
          disabled: c.sending || c.saving,
          onClick: () => void actions.saveCompose(false),
        },
        "Save draft",
      ),
    )
  } else {
    footerLeft.appendChild(
      el(
        "button",
        {
          class: "key-btn is-primary",
          type: "button",
          dataset: { composeAction: "save-primary" },
          disabled: c.sending || c.saving,
          onClick: () => void actions.saveCompose(false),
        },
        c.saving ? "Saving…" : "Save draft",
      ),
    )
    footerLeft.appendChild(keycaps([modSymbol(), "S"]))
  }

  footerLeft.appendChild(
    el(
      "button",
      {
        class: "key-btn",
        type: "button",
        dataset: { composeAction: "discard" },
        disabled: c.sending || c.saving,
        onClick: () => void actions.discardCompose(),
      },
      "Discard",
    ),
  )

  const wrap = el(
    "div",
    { class: "compose-wrap" },
    fields,
    subjectInput,
    el(
      "div",
      { class: "compose-body-scroll" },
      bodyArea,
      c.draft.quote ? el("div", { class: "compose-quote" }, c.draft.quote) : null,
    ),
    c.error ? el("p", { class: "compose-error", role: "alert" }, c.error) : null,
    el(
      "div",
      { class: "compose-footer" },
      footerLeft,
      el("span", { class: "compose-status", id: "compose-status" }, statusText),
    ),
  )

  return el("main", { class: "tray" }, wrap)
}
