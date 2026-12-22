# Settings

Depaper reads the settings of paperless-ngx v3.6.3 under their existing names, which start with `PAPERLESS_`. An environment file or a `paperless.conf` that works there works here.

**Most settings have no effect yet, because Depaper is in early development.** The log of each start lists the ones that you have set and that this version does not use, see [messages at the start](#messages-at-the-start).

One setting is required: `PAPERLESS_SECRET_KEY`. The server signs data with it that leaves the server. Use a long random text, for example the output of `openssl rand -hex 32`. `depaper migrate` only prepares the database and works without the key.

## Sources

The first source that has a value wins:

1. a [secret file](#secret-files) that the environment names
2. the environment of the process
3. a secret file that the configuration file names
4. the configuration file
5. the default

Later, the settings page of the web interface will come before all of them ([#80](https://github.com/stokaro/depaper/issues/80)).

## Configuration file

Depaper reads one file, the first of these that exists:

1. the path in the environment variable `PAPERLESS_CONFIGURATION_PATH`
2. `/usr/src/paperless/paperless.conf`
3. `/etc/paperless.conf`
4. `/usr/local/etc/paperless.conf`

```sh
# A comment
PAPERLESS_TIME_ZONE=Europe/Berlin
export PAPERLESS_OCR_LANGUAGE="deu+eng"   # export has no meaning, and a comment can follow
PAPERLESS_FILENAME_FORMAT='{{ created_year }}/{{ title }}'
PAPERLESS_DATA_DIR=${HOME}/paperless/data
```

- Without quotes, a value ends at the end of the line or before a space with a `#`.
- With quotes, a value can have several lines. Write `\"` or `\'` for a quote and `\\` for a backslash. In double quotes, `\n`, `\r` and `\t` stand for control characters.
- `${NAME}` inserts an environment variable or an earlier line, with all kinds of quotes. `${NAME:-text}` inserts the text when there is no value.
- When a name appears twice, the last line counts.

A line that Depaper cannot read has no effect. The log has its number.

## Values

| Type | Syntax |
| --- | --- |
| Truth value | `true`, `1`, `t`, `y`, `yes`, or `false`, `0`, `f`, `n`, `no`, in upper or lower case |
| Number | digits, for some settings with a decimal point |
| List | items with commas between them |
| Choice | one of the listed values, in exactly this spelling |
| Path | absolute, or relative to the working directory of the program |
| Schedule | a cron expression with five fields, or `disable` |
| JSON | an object or an array |

A wrong value stops the start, also for a setting without an effect yet. The log names each variable with a wrong value. For JSON it gives the line and the column. It never shows a value that can be a secret.

An empty value is a wrong truth value, number, choice or JSON text. For addresses, ports, paths and texts it means that the setting is not set.

## Secret files

A variable with `_FILE` at the end of its name contains the path of a file, and the content of that file becomes the value. This is how Docker secrets work:

```yaml
environment:
  PAPERLESS_DBPASS_FILE: /run/secrets/database
```

- The file replaces a value that is set directly. If the two are different, the log has a warning.
- Depaper removes one newline at the end of the file, because most editors add one. paperless-ngx keeps it.
- If the file cannot be read, the log names the variable, and the start goes on without it.
- The log never shows the content.
- `PAPERLESS_MODEL_FILE` and `PAPERLESS_OCR_SKIP_ARCHIVE_FILE` are settings of their own and do not name a secret file.

paperless-ngx has this rule only in its container and only for the environment. Depaper has it everywhere, so that a service of systemd can use it too, and so that the program does not have to find out whether it runs in a container. Installations that work with paperless-ngx keep working: a variable that it ignored matters only when its file exists.

## Messages at the start

| Message | Meaning |
| --- | --- |
| `Depaper does not know these settings` | There is no such setting. Look for a spelling mistake. |
| `this version of Depaper does not use these settings yet` | The names and the values are correct, but the function does not exist yet. Do not rely on it. |
| `Depaper does not need these settings` | They belong to a part that Depaper does not have, such as the message broker. You can remove them. |

`PAPERLESS_DEBUG=true` makes the log more detailed. Answers of the server never show internals, with or without it.
