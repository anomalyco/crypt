# Crypt

> Your mail, on your machines. A local-first mail client for Gmail and IMAP from Anomaly.

Crypt is a local-first mail client for Gmail and IMAP. A small server on your own Mac or PC downloads your mail and keeps it there; the desktop app, a browser page and your phone are windows onto it. Runs on macOS, Windows and Linux. Source: https://github.com/anomalyco/crypt

## How it works

1. **Your computer.** Crypt's background server fetches your mail directly from Gmail or your IMAP provider and stores it on your computer.
2. **Your devices.** The desktop app, a browser and your phone connect to your server over your home network or tailnet. Join a second Mac and they share the mail.
3. **Direct connection.** Mail syncs directly between your provider and your computers. Anomaly never receives your passwords or Google sign-in. Optional remote access routes encrypted traffic that the relay cannot read.

## Why Crypt asks for your Gmail

Crypt is an email client. When you add a Gmail account, Google asks for the `gmail.modify` permission ("Read, compose, and send emails from your Gmail account"). Crypt uses it directly from your computer to:

- download your messages, threads, labels and attachments so you can read and search them;
- archive, star, label, mark read or unread, and move mail to and from Gmail's Trash;
- sync drafts and send mail you write, including from your send-as aliases;
- stay in sync with changes you make in Gmail.

Crypt does not ask for contacts, calendar, files or profile data, and `gmail.modify` cannot permanently delete mail.

Your Google sign-in token stays in your computer's credential store and is used by Crypt on that computer. Remove the account in Crypt to delete its mail and sign-in locally, and revoke access at any time at https://myaccount.google.com/connections.

Crypt's use and transfer to any other app of information received from Google APIs will adhere to the Google API Services User Data Policy (https://developers.google.com/terms/api-services-user-data-policy), including the Limited Use requirements.

## Download the Mac beta

- macOS, Apple silicon: https://anoma.ly/release/crypt/desktop/%VITE_MAC_CHANNEL%/macos-arm64-dmg
- macOS, Intel: https://anoma.ly/release/crypt/desktop/%VITE_MAC_CHANNEL%/macos-x64-dmg

### Dev builds

- Windows x64: https://anoma.ly/release/crypt/desktop/dev/windows-x64-setup
- Linux x64 (AppImage): https://anoma.ly/release/crypt/desktop/dev/linux-x64-appimage
- Linux arm64 (AppImage): https://anoma.ly/release/crypt/desktop/dev/linux-arm64-appimage
- Linux install script (run with `CRYPT_CHANNEL=dev bash install-crypt.sh`): https://anoma.ly/release/crypt/desktop/dev/linux-install

### Headless Linux server

Point your HTTPS proxy at Crypt’s loopback service, then run:

```sh
curl -fsSL %VITE_SITE_URL%/install | CRYPT_CHANNEL=dev sh -s -- --server --host mail.example.com
```

Open the one-time sign-in link the installer prints. The server starts at boot and needs no desktop.

## Policies

- Privacy policy: https://anoma.ly/crypt/privacy/
- Terms: https://anoma.ly/crypt/terms/
- Contact: crypt@nightmail.dev
