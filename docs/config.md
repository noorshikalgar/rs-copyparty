# Config

Without a config, `rs-copyparty <folder>` shares one folder, read-only, with everyone.
With `-c rs-copyparty.toml` you get accounts, groups and several volumes.

```toml
[server]
port = 3923              # optional; --port wins
bind = "0.0.0.0"         # optional; --bind wins
login_attempts = 9       # failed sign-ins from one address within an hour before it is locked out
lockout_minutes = 1440   # how long it stays locked out
session_days = 30        # how long a sign-in lasts

[users]
noor = "$argon2id$v=19$m=19456,t=2,p=1$..."   # from: rs-copyparty --hash-password
sara = "plain text works, but logs a warning"

[groups]
family = ["noor", "sara"]

[[volume]]
url = "/"                # where it appears in the browser
path = "D:/share"        # folder on disk; relative paths start at the config file's folder
name = "Home"            # optional; defaults to the folder name (or the last part of url)
section = "Family"       # optional sidebar section; volumes with the same label are listed together
access = { read = ["*"], rw = ["@family"] }

[[volume]]
url = "/private/noor"    # "private" becomes a folder that only leads here
path = "D:/noor"
access = { all = ["noor"] }
```

## Access

`access` maps **what** to **who**.

| What | Means |
|------|-------|
| `read` (`r`) | list folders, open and download files |
| `write`, `upload` (`w`) | upload, make folders |
| `move` (`m`) | move and rename |
| `delete` (`d`) | delete |
| `get` (`g`) | download with an exact link, but no listing |
| `admin` (`a`) | see and remove everyone's share links on the volume |
| `all` (`A`) | everything |

Letters combine like in copyparty: `rw`, `rwmd`.

| Who | Means |
|-----|-------|
| `"*"` | everyone, signed in or not |
| `"@acct"` | everyone who is signed in |
| `"@family"` | members of group `family` |
| `"noor"` | the user `noor` |
| `"-sara"`, `"-@kids"` | take them back out of this rule |

A user gets every permission from every rule that matches them.

## What people see

- Volumes you can't use are not listed anywhere: not in the sidebar, not in folder listings.
- A folder on disk with the same name as a mounted volume is hidden from everyone; the volume takes its place.
- Opening a link to something you can't open:
  - signed out: **Sign in** (the content never shows);
  - signed in: **Your account can't open this folder**;
  - `get` only: **This folder is link-only**;
  - doesn't exist: **This folder doesn't exist**.
- Dotfiles (`.env`, `.git`) are never listed or served.

## Mistakes

The server refuses to start and names the exact place. For example:

```
config rs-copyparty.toml: [[volume]] url "/music" access read: "nora" is not a user (users: noor, sara). Use "*" for everyone.
```

Unknown keys (`[srever]`) are errors too: a typo in a permission file is a security bug.

## Sign-in

- Browsers: the sign-in dialog sets an `HttpOnly`, `SameSite=Lax` cookie. Sign-ins are kept in `sessions.json` (by token hash) and survive restarts.
- Tools (curl, scripts): `Authorization: Basic`, e.g. `curl -u noor:pw http://host:3923/file.txt`.
- Wrong user and wrong password get the same answer, in the same time.
