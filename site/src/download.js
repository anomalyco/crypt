// The hero's Download button points at this visitor's build when the platform is clear, and the install
// command gets a Copy button. Without JavaScript both links still go to #download.
const RELEASE = "https://anoma.ly/release/crypt/desktop/dev/"

function osOf() {
  const uad = navigator.userAgentData
  const ua = navigator.userAgent || ""
  const platform = (uad && uad.platform) || navigator.platform || ""
  const both = platform + " " + ua
  if (/iPhone|iPad|iPod/.test(ua) || (/Mac/i.test(platform) && navigator.maxTouchPoints > 1)) return "ios"
  if (/Android/i.test(both)) return "android"
  if (/CrOS|Chrome OS/i.test(both)) return "chromeos"
  if (/Mac/i.test(platform) || /Macintosh/.test(ua)) return "mac"
  if (/Win/i.test(platform) || /Windows/.test(ua)) return "windows"
  if (/Linux|X11/i.test(both)) return "linux"
  return ""
}

// Only Chromium says which Mac it runs on; Safari and Firefox report Intel on every Mac, so they get #download.
async function macArch() {
  const uad = navigator.userAgentData
  if (!uad || !uad.getHighEntropyValues) return ""
  try {
    const { architecture } = await uad.getHighEntropyValues(["architecture"])
    return architecture === "arm" ? "arm64" : architecture === "x86" ? "x64" : ""
  } catch {
    return ""
  }
}

async function pointButton() {
  const button = document.getElementById("hero-dl")
  if (!button) return
  const point = (label, href, title) => {
    button.textContent = label
    button.href = href
    if (title) button.title = title
  }
  const os = osOf()
  if (os === "mac") {
    point("Download for macOS", "#download")
    const arch = await macArch()
    if (arch === "arm64") point("Download for macOS", RELEASE + "macos-arm64-dmg", "Disk image for Apple silicon Macs")
    else if (arch === "x64") point("Download for macOS", RELEASE + "macos-x64-dmg", "Disk image for Intel Macs")
  } else if (os === "windows") {
    point("Download for Windows", RELEASE + "windows-x64-setup", "Signed installer for Windows on x64")
  } else if (os === "linux") {
    point("Download for Linux", "#download")
  }
}

function copyButtons() {
  if (!navigator.clipboard) return
  for (const button of document.querySelectorAll("button[data-copy]")) {
    let timer = 0
    button.hidden = false
    button.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(button.dataset.copy)
        button.textContent = "Copied"
      } catch {
        button.textContent = "Copy failed"
      }
      clearTimeout(timer)
      timer = setTimeout(() => (button.textContent = "Copy"), 1600)
    })
  }
}

pointButton()
copyButtons()
