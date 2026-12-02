# Crypt

> Your mail, on your machines. A local-first mail client for Gmail and IMAP from Anomaly.

Crypt is a local-first mail client for Gmail and IMAP. A small server on your own Mac or PC downloads your mail and keeps it there; the desktop app, a browser page and your phone are windows onto it. Runs on macOS, Windows and Linux. Source: https://github.com/anomalyco/crypt

## How it works

1. **Your computer.** Crypt's background server fetches your mail directly from Gmail or your IMAP provider and stores it on your computer.
2. **Your devices.** The desktop app, a browser and your phone connect to your server over your home network or tailnet. Join a second Mac and they share the mail.
3. **Direct connection.** Mail syncs directly between your provider and your computers. Anomaly never receives your app passwords or sign-in tokens. Optional remote access routes encrypted traffic that the relay cannot read.

## Connecting Gmail

Add Gmail or Google Workspace with an app password from https://myaccount.google.com/apppasswords. Crypt reads and manages mail over IMAP and sends over SMTP. The app password grants full mailbox access, including sending and deleting mail. Your Gmail IMAP settings determine what happens when you delete a message. It does not grant access to your contacts, calendar or Drive.

Crypt keeps the app password in your computer's credential store. Revoke it on Google's App passwords page. Accounts already signed in with Google keep working; see https://anoma.ly/crypt/privacy/#google for their permissions and how to disconnect them.

## Download the beta

Signed dev-channel beta builds for macOS, Windows and Linux. iOS is coming soon. Outlook accounts aren’t supported yet.

- macOS, Apple silicon (disk image): https://anoma.ly/release/crypt/desktop/dev/macos-arm64-dmg
- macOS, Intel (disk image): https://anoma.ly/release/crypt/desktop/dev/macos-x64-dmg
- Windows x64 (installer): https://anoma.ly/release/crypt/desktop/dev/windows-x64-setup
- Linux x64 (AppImage): https://anoma.ly/release/crypt/desktop/dev/linux-x64-appimage
- Linux arm64 (AppImage): https://anoma.ly/release/crypt/desktop/dev/linux-arm64-appimage
- Linux x64 (Debian / Ubuntu .deb): https://anoma.ly/release/crypt/desktop/dev/linux-x64-deb
- Linux arm64 (Debian / Ubuntu .deb): https://anoma.ly/release/crypt/desktop/dev/linux-arm64-deb
- Linux install script (run with `CRYPT_CHANNEL=dev bash install-crypt.sh`): https://anoma.ly/release/crypt/desktop/dev/linux-install

## Policies

- Privacy policy: https://anoma.ly/crypt/privacy/
- Terms: https://anoma.ly/crypt/terms/
- Contact: crypt@nightmail.dev
