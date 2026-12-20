import type { Actions } from "../actions"
import { el } from "../dom"
import type { AppState } from "../types"

export function renderLogin(state: AppState, actions: Actions): HTMLElement {
  const input = el("input", {
    class: "login-input",
    type: "password",
    name: "secret",
    placeholder: "Access key",
    autocomplete: "current-password",
    spellcheck: "false",
    "aria-label": "Access key",
    disabled: state.loginBusy,
  })

  const btn = el(
    "button",
    {
      class: "key-btn is-primary login-submit",
      type: "submit",
      disabled: state.loginBusy,
    },
    state.loginBusy ? "Signing in…" : "Sign in",
  )

  const form = el(
    "form",
    {
      class: "login-form",
      onSubmit: (ev: SubmitEvent) => {
        ev.preventDefault()
        const secret = input.value.trim()
        if (!secret || state.loginBusy) return
        void actions.login(secret)
      },
    },
    input,
    btn,
  )

  const card = el(
    "main",
    { class: "login-card" },
    el("img", { class: "login-icon", src: "./icon.png", alt: "Crypt", width: 60, height: 60 }),
    el("h1", { class: "login-title" }, "Crypt"),
    el("p", { class: "login-sub" }, "Sign in to your Crypt server."),
    form,
    state.loginError ? el("p", { class: "login-error", role: "alert" }, state.loginError) : null,
    el("p", { class: "login-hint" }, "Find the access key in service.json or the terminal output."),
  )

  queueMicrotask(() => input.focus())

  return el("div", { class: "shell is-centered" }, card)
}
