// Before the first paint: the page's ground is the app's, also where Settings chose light or dark.
try {
  const mode = JSON.parse(localStorage.getItem('inbox.settings') ?? '{}').appearance;
  const dark = { light: false, dark: true }[mode];
  if (dark !== undefined) {
    const ground = dark ? '#111112' : '#fbfbfa';
    const root = document.documentElement;
    root.style.background = ground;
    root.style.color = dark ? '#ececec' : '#1b1c1d';
    root.style.colorScheme = dark ? 'dark' : 'light';
    for (const meta of document.querySelectorAll('meta[name="theme-color"]')) meta.content = ground;
  }
} catch {}
