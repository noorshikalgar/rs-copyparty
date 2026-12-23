# Config

The full guide is on the website: **[Configuration](https://noorshikalgar.github.io/rs-copyparty/docs/config.html)**
(source: `site/docs/config.html`), with [recipes](https://noorshikalgar.github.io/rs-copyparty/docs/config.html#recipes)
and [troubleshooting](https://noorshikalgar.github.io/rs-copyparty/docs/config.html#troubleshooting).
Docker and file ownership: [Docker & Portainer](https://noorshikalgar.github.io/rs-copyparty/docs/docker.html#files-on-disk).

This page is the short version.

```toml
[users]
alex = "change-me"       # or a hash from: rs-copyparty --hash-password
sam = "change-me-too"

[groups]
team = ["alex", "sam"]

[[volume]]
url = "/"                # address in the browser
path = "/srv/share"      # folder on disk; in Docker: the path inside the container
access = { read = ["*"], rwmd = ["@team"] }
```

| Letter | Word | Allows |
|--------|------|--------|
| `r` | `read` | look, download, zip, search |
| `w` | `write`, `upload` | upload, make folders |
| `m` | `move` | rename, move |
| `d` | `delete` | delete to the trash, undo |
| `g` | `get` | open a file by its exact link, no listing |
| `a` | `admin` | see and remove everyone's share links, nothing else |
| `A` | `all` | all of the above |

- Each permission is separate: `rw` uploads but does not rename or delete. Use `rwmd` for that.
- Who: `"*"` everyone, `"@acct"` everyone signed in, `"@team"` a group, `"alex"` a user, `"-sam"` not in this rule.
- Rules that match the same person add up. Volumes don't inherit rules from each other, so a
  folder with its own volume is locked for everyone its rules leave out
  ([recipe](https://noorshikalgar.github.io/rs-copyparty/docs/config.html#recipe-lock)).
- The config is read at start: restart after a change. Any mistake stops the start and names the place.
- `.` (`dots`) is accepted and reserved; it has no effect. Dotfiles are never served.
