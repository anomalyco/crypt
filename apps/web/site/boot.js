// Starts the app, and brings it back once after a failure: a panic ends the module's instance, so
// the page loads again by itself. A second failure within half a minute stops there and says so.
import init from './app.js';

const status = document.querySelector('#status');
// Nothing to read unless the app is slow to come; the app takes this away with its first frame.
const slow = setTimeout(() => {
  if (!status.isConnected) return;
  status.className = 'loading';
  status.textContent = 'Loading';
}, 1500);
const AGAIN = 'inbox.reloaded';
const HALF_MINUTE = 30_000;

function say(text) {
  clearTimeout(slow);
  document.body.append(status);
  status.className = '';
  for (const canvas of document.querySelectorAll('canvas')) canvas.remove();
  status.replaceChildren(text + ' ');
  const again = document.createElement('a');
  again.href = location.pathname;
  again.textContent = 'Open Crypt again';
  status.append(again);
}

let ended = false;
function failed(error) {
  // Only what ends the instance: a trap (a panic), or the module's own stack running out.
  const stack = String(error?.stack ?? '');
  const trap = error instanceof WebAssembly.RuntimeError || (error instanceof RangeError && stack.includes('wasm'));
  if (!trap || ended) return;
  ended = true;
  console.error('Crypt stopped:', error);
  let last = 0;
  try { last = Number(sessionStorage.getItem(AGAIN)) || 0; } catch {}
  if (Date.now() - last < HALF_MINUTE) {
    say('Crypt stopped twice in a row.');
    return;
  }
  try { sessionStorage.setItem(AGAIN, String(Date.now())); } catch { say('Crypt stopped.'); return; }
  location.reload();
}
addEventListener('error', (e) => failed(e.error));
addEventListener('unhandledrejection', (e) => failed(e.reason));

// Without WebGPU the app draws with the processor instead (Rune's own fallback).
try {
  await init();
} catch (error) {
  failed(error);
  if (!ended) {
    console.error(error);
    say(error instanceof WebAssembly.CompileError ? 'Crypt needs a newer browser: a current Chrome, Edge, Safari or Firefox.' : 'Crypt could not start.');
  }
}
