# StreamDeck v0.4.11

Server-side rename: the server app owns the PC name; clients receive it live.

## What changed

- **Server app → Settings → Server name** now has an editable name field and a
  **Rename server** button (1–48 characters). Renaming:
  - persists `[identity] name` in the server config, preserving the rest of the
    file and its comments;
  - updates the live server identity and mDNS advertisement;
  - broadcasts `ServerRenamed` over the existing event stream to every connected
    client, so Windows and Android apps update their headers and cached names
    immediately;
  - makes the new name appear in future Hello replies and newly discovered
    client entries as well.
- **Clients can no longer rename the server.**
  - Removed the rename form from the client Settings page and from the PC list
    (server picker).
  - Removed the `rename_server` Tauri command and its generated JS binding.
  - Removed the client-core rename RPC.
  - The server still recognizes the old wire request for compatibility, but
    always rejects it with `InvalidRequest` and the message:
    *“Only the StreamDeck Server app on this PC can rename the server. Open
    Settings on the PC.”* Older installed clients therefore cannot rename it
    either.
- The client Settings page and PC list remain read-only for the server name and
  continue to show the latest name pushed by the server.
- No wire/protocol version change (still protocol v6).

![Server app Settings with the new Server name card](assets/server-settings-rename.png)

## Verification

- Server loopback test: a client `RenameServer` request returns
  `InvalidRequest` and does not change the name; a server-side rename persists
  the config, broadcasts `ServerRenamed` to both connected sessions, and a new
  Hello receives the new name.
- Server-app rendered capture confirmed the new Settings card; Angular tests:
  28 files / 126 tests passed after removing the client rename UI and binding.
- Rust server-app tests still pass.

## Asset SHA-256

```text
06739042e70595718e3bd489887a39b629d6e92b5a7ff98cd82b094e20b28e96  StreamDeck-0.4.11-android.apk
f47a27162131fdbd205d3a428c2cd60221638cf4bd9620eaa2312723de6ca616  StreamDeck-0.4.11-windows-x64-client.exe
bcd5c8a3eb897489d458823f52b367ddd6e2af7ff19bbd6c2ded9b3a2407a737  StreamDeck-Client-Setup-0.4.11-windows-x64.exe
0c987c8925d3025149df3b71482d90ce0781007fe3f685f65c879acc88a85f59  StreamDeck-Server-0.4.11-windows-x64.exe
6d5489d3873402e041b400d76c913dc2d8c6439c8e89288c38b02c3780599780  StreamDeck-Server-App-0.4.11-windows-x64.exe
```
