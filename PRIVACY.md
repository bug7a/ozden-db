# Privacy of Ozden DB

Ozden DB is a desktop app that edits MySQL, PostgreSQL and SQLite databases. It has no account, no telemetry, no
analytics, no ads and no update check: **nothing about you or your data is sent to the author or to anyone else.**

## What it keeps, on your computer only

In the folder of its settings (on Windows `%APPDATA%\io.github.bug7a.ozden-db`, or the folder of its package when it
comes from the Microsoft Store; on macOS `~/Library/Application Support/io.github.bug7a.ozden-db`; on Linux
`~/.config/io.github.bug7a.ozden-db`):

- `connections.json`: the connections you saved (a name, a server, a port, a user, a database, the SSH server), never
  a password;
- `preferences.json`: the choices of Settings (the theme, the size of the text) and the connection open when you
  closed the app;
- `history.json`: the queries you ran in the SQL tab (a query that may hold a password is never written);
- `tabs.json`: the tabs that were open for each connection;
- `known_hosts`: the keys of the SSH servers you accepted.

A password you choose to keep goes to the password store of your system (the Credential Manager of Windows, the
Keychain of macOS, the Secret Service of Linux), never to a file. Deleting a connection deletes its passwords.

## What it sends, and where

Ozden DB connects only to the database servers and SSH servers that you enter, with the user and the password you
give, to read and change the data you ask for. A SQLite file is opened on your computer. A link of the About window
opens in your browser only when you click it.

The window of the app is the web view of your system (WebView2 on Windows, WebKit on macOS and Linux); what that
component of the system may send is governed by the settings of your system.

## The website

The website (https://bug7a.github.io/ozden-db/) is served by GitHub Pages; it sets no cookie and has no analytics.
GitHub may keep the logs of its servers: see the privacy statement of GitHub.

## Contact

Questions about this page: open an issue at https://github.com/bug7a/ozden-db/issues.

Last change: 8 December 2026.
