# Run Depaper behind a reverse proxy

A reverse proxy ends HTTPS and sends the requests on to Depaper. This page has a working configuration for nginx, Traefik and Caddy, and explains the settings that belong to it.

`dev/proxies/test.sh` starts all three with the files in [dev/proxies](../dev/proxies) and signs in with Chromium, Firefox and WebKit. CI runs it for each pull request. The tests cover a complete host name, a path that the proxy keeps in the request, and a path that it removes.

## The settings

For the address `https://docs.example.com`:

```sh
PAPERLESS_URL=https://docs.example.com
PAPERLESS_TRUSTED_PROXIES=172.20.0.5
PAPERLESS_PROXY_SSL_HEADER='["HTTP_X_FORWARDED_PROTO", "https"]'
PAPERLESS_COOKIE_SECURE=true
```

Add these two for the address `https://example.com/paperless/`, and set `PAPERLESS_URL` to `https://example.com` without the path:

```sh
PAPERLESS_FORCE_SCRIPT_NAME=/paperless
PAPERLESS_COOKIE_PREFIX=paperless_
```

| Setting | Meaning |
| --- | --- |
| `PAPERLESS_URL` | The public address, with the protocol and without a path. It is an allowed host, and its pages may use the API with a session. The links in mails start with it. |
| `PAPERLESS_ALLOWED_HOSTS` | More host names, with commas between them, without a protocol and a port. `.example.com` stands for the domain and all its subdomains, and `*` for every name. |
| `PAPERLESS_TRUSTED_PROXIES` | All IP addresses of your proxies, or networks such as `172.20.0.0/16`. Host names have no effect. |
| `PAPERLESS_ALLAUTH_TRUSTED_PROXY_COUNT` | How many proxies add an address to `X-Forwarded-For`. Without it, the list above decides, see [below](#which-headers-count). |
| `PAPERLESS_ALLAUTH_TRUSTED_CLIENT_IP_HEADER` | A header in which your proxy writes the address of the client, for example `X-Real-IP`. Your proxy must replace a header that the client sends. |
| `PAPERLESS_PROXY_SSL_HEADER` | The header that says whether the client uses HTTPS, and the value that means yes. |
| `PAPERLESS_USE_X_FORWARD_HOST` | `true` if the proxy changes `Host` and writes the original into `X-Forwarded-Host` |
| `PAPERLESS_USE_X_FORWARD_PORT` | `true` if the public port is only in `X-Forwarded-Port` |
| `PAPERLESS_FORCE_SCRIPT_NAME` | The path in front of all addresses. It cannot start with an address of Depaper itself, for example `/documents` or `/api`. The server does not start with such a path, because it has two meanings if the proxy removes it. |
| `PAPERLESS_STATIC_URL` | Another path for the static files. An address on another server has no effect, because Depaper delivers these files itself. |
| `PAPERLESS_COOKIE_PREFIX` | The start of the cookie names. Two installations on one host name need different ones, because browsers send cookies to both. |
| `PAPERLESS_COOKIE_SECURE` | With `true`, all cookies of Depaper have the attribute `Secure`. Nobody can sign in under an `http://` address then. Some browsers make an exception for `http://localhost`, and never for another name or address of the computer. |
| `PAPERLESS_CSRF_TRUSTED_ORIGINS` | Other origins whose pages may change something with a session, for example `https://portal.example.com` |
| `PAPERLESS_CORS_ALLOWED_HOSTS` | Other origins whose scripts may read answers. The default is empty. |

## Which headers count

One middleware decides for each request who the client is and which address it used. Everything else in the server asks for its result: the log, the limits, the links and the check of `Origin`.

The address of the client:

- `X-Forwarded-For` counts only when the connection comes from an address in `PAPERLESS_TRUSTED_PROXIES`. Without the setting it never counts.
- Each proxy adds the address that it sees at the right end. Depaper reads from there, skips the addresses of your proxies and takes the next one. So an entry that a visitor adds has no effect, and the list can have more addresses than you have proxies, for example the IPv4 and the IPv6 address of the same one.
- Each entry of the list explains one proxy, also a network. The proxy that connects to Depaper uses the first one. So with `172.20.0.0/16` alone, the last address of the header is the client, also if it is in this network. This matters because Docker can show visitors with the address of its gateway.
- For two proxies in one network, name both addresses or set `PAPERLESS_ALLAUTH_TRUSTED_PROXY_COUNT=2`. Otherwise the outer one counts as the client, and all visitors behind it count as one. The log names its address once.
- The other way around, a visitor can look like a second proxy and choose the address that Depaper sees. This happens when a second entry fits the address of the visitor. Examples are a network next to other entries, and the address of the Docker gateway next to the one of the proxy, as in `172.20.0.5,172.20.0.1`. Name the gateway only if your proxy runs outside of Docker and connects through it, and then without a second address. Or set the number of your proxies, which is right in every case. The start has a warning about a network next to other entries, and the log names each address once that counts as a second proxy.
- With `PAPERLESS_ALLAUTH_TRUSTED_PROXY_COUNT`, Depaper takes the address at this place from the right end, whatever it is.
- The header in `PAPERLESS_ALLAUTH_TRUSTED_CLIENT_IP_HEADER` follows the same list. Without a list, its address is only in the log, and the limits use the address of the connection.

The host, the port and the protocol:

- They count as soon as their setting is on, whoever sends them. The list of the proxies has no part in it, as in v3.6.3.
- The host from `X-Forwarded-Host` must be an allowed one, like the one in `Host`.
- Somebody who writes these headers changes only the answer to the own request. No answer stays in a cache on the way, except for files that are the same for everybody, such as the scripts and the logo. Nothing from these headers is stored or sent to other people.

Do not open the port of Depaper to visitors when a proxy stands in front of it.

If the proxy is not in the list, Depaper sees only its address, and all users count as one:

- Everybody together has 5 requests for a token in a minute. Somebody who sends wrong ones all the time takes them from the others.
- A filter such as fail2ban, which reads the failed sign-ins in the [log files](logs.md), blocks the proxy, and by that everybody.
- With many wrong passwords, a sign-in takes some seconds, because only the names of the accounts take turns. The queue has 64 places for each check that runs at the same time. A program that keeps more requests than that open can use them all, and then others get the answer 503. This stops everybody if each request has another name, and only one user if all requests have the name of this user.

An API token that an app has already works in all these cases.

## Sign-in at the proxy

**Check the environment before upgrading.** Older Depaper builds ignored the [four sign-in settings](settings.md#sign-in) for proxy accounts and automatic sign-in. Remove them unless you intend to use them. They are off by default.

1. Make the server reachable only from the proxy, including over IPv6. Set `PAPERLESS_TRUSTED_PROXIES` to the address or network of the immediate proxy. Depaper checks the connection address. Without a list, **anyone who can reach the server can claim any account**.
2. Authenticate visitors at the proxy. Require a second factor there if needed. Strip any identity header from the visitor and set a single `Remote-User` header from the verified account name. Cover every path including the API and live connections. Never forward a name supplied by the browser.
3. Set `PAPERLESS_ENABLE_HTTP_REMOTE_USER=true` to open the interface. An API request can use the resulting session. The header alone has no effect on the API. Instead, set `PAPERLESS_ENABLE_HTTP_REMOTE_USER_API=true` to accept the identity on both pages and API calls. The API accepts changes with this header without a CSRF token. Protect the proxy against requests from other sites.
4. For a different header, use the CGI spelling in `PAPERLESS_HTTP_REMOTE_USER_HEADER_NAME`. Start with `HTTP_` and replace hyphens with underscores. Only letters A through Z, digits and underscores belong after the prefix. The actual header on the wire must use hyphens. Depaper ignores a header with underscores.

The name must match exactly. A new account starts without a password, groups or permissions, even on an empty server. [Create an administrator](settings.md#first-administrator) first. Check that the account gets only the permissions you grant. An inactive account cannot sign in.

An accepted identity replaces a different browser session. An empty or missing header leaves the session in place. Signing out of Depaper alone does not sign you out at the proxy. Make sure a shared browser loses both sessions when a user leaves. Keep the server private even if you require a second factor at the proxy. Users can still set a password or create an API token in their [profile](profile.md).

**Automatic sign-in** with `PAPERLESS_AUTO_LOGIN_USERNAME` needs no proxy or second factor. A visitor without a session gets the named account, even if it is an administrator. A missing or inactive account leaves the ordinary sign-in in place. Changes through the session need a CSRF token. The token endpoint still checks the supplied password.

## Connections

Depaper has [limits for its connections](settings.md#connections). A proxy in `PAPERLESS_TRUSTED_PROXIES` has no limit for its address, because it speaks for many visitors. So the proxy must protect itself and Depaper from a visitor who opens too many: with `limit_conn` in nginx, or with the middleware `inFlightReq` in Traefik. A live connection behind such a proxy counts for the address of its visitor.

If the proxy is not in the list, all visitors together share the connections of one address. The log says when they are not enough.

Depaper closes a connection after 3 minutes without a request. A proxy must close its own ones earlier. Otherwise it can send a request at the moment when Depaper closes, and the visitor sees the error 502. The defaults are fine: 60 seconds in nginx (`keepalive_timeout` in `upstream`), 90 seconds in Traefik (`idleConnTimeout`) and 2 minutes in Caddy (`keepalive`).

Depaper speaks HTTP/1.1 with the proxy. The proxy can offer HTTP/2 and HTTP/3 to the visitors.

## nginx

nginx sends the headers of a visitor on. It has to replace each header that Depaper reads.

```nginx
map $http_upgrade $connection_upgrade {
  default upgrade;
  "" "";
}

server {
  listen 443 ssl;
  server_name docs.example.com;
  client_max_body_size 0;

  location / {
    proxy_pass http://depaper:8000;
    proxy_http_version 1.1;
    proxy_set_header Upgrade $http_upgrade;
    proxy_set_header Connection $connection_upgrade;
    proxy_set_header Host $http_host;
    proxy_set_header X-Forwarded-Proto $scheme;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
  }
}
```

Without `client_max_body_size`, nginx refuses each request of more than 1 MB with the status 413: most scans, and a change of more than about 150,000 documents at once. The value 0 means that nginx has no limit. Depaper has [its own ones](imports.md).

The `map` stands outside of `server`. It belongs to the [live connection](live-connection.md), like the lines with `Upgrade` and `Connection`. Without them everything else works, but an open page hears of news later.

The server builds the [ZIP file of selected documents](documents.md#the-files-of-many-documents) before it sends the response headers. For large selections, allow enough time for this step in the proxy.

Keep the `X-Frame-Options: SAMEORIGIN` header from Depaper. The browser uses a frame on the same origin to show files and to start downloads of selected documents.

Set `X-Forwarded-Host`, `X-Forwarded-Port` or the header of the client address in the same way if one of your settings uses it.

For a path, use `location /paperless/`. The path stays in the request with `proxy_pass http://depaper:8000;`, and nginx removes it with `proxy_pass http://depaper:8000/;`. Both work.

## Traefik

Traefik lets the live connection through without a setting. For this connection it writes `wss` into `X-Forwarded-Proto`, which means the same to Depaper as `https`. It sets `X-Forwarded-Host`, `X-Forwarded-Proto` and `X-Forwarded-For` itself and ignores the ones of a visitor.

```yaml
http:
  routers:
    depaper:
      rule: Host(`docs.example.com`)
      service: depaper
      tls: {}
  services:
    depaper:
      loadBalancer:
        servers:
          - url: http://depaper:8000
```

For a path, add ``&& (Path(`/paperless`) || PathPrefix(`/paperless/`))`` to the rule. The middleware `stripPrefix` is possible and not necessary.

## Caddy

Caddy sets the same headers itself, and it lets the live connection through.

```caddyfile
docs.example.com {
	reverse_proxy depaper:8000
}
```

For a path:

```caddyfile
example.com {
	redir /paperless /paperless/
	handle /paperless/* {
		reverse_proxy depaper:8000
	}
}
```

`handle_path` instead of `handle` removes the path, which works too.

## When something does not work

| What you see | Reason |
| --- | --- |
| Status 400, "This server has another name" | The host name is not allowed. The log has the name and the header that it comes from. Set `PAPERLESS_URL`, or add the name to `PAPERLESS_ALLOWED_HOSTS`. If the proxy changes `Host`, set `PAPERLESS_USE_X_FORWARD_HOST`. |
| "This page has another address than the server knows" | Depaper sees another address than the browser. The log has both. Set `PAPERLESS_URL`. If you use more than one address, check `PAPERLESS_PROXY_SSL_HEADER`. |
| "Your browser did not send the cookie of this page" | `PAPERLESS_COOKIE_SECURE` is on, and the browser uses HTTP. Or the browser refuses cookies. |
| Links to the next page of a list in the API start with `http://` | `PAPERLESS_PROXY_SSL_HEADER` is missing, or the proxy does not send the header. |
| The upload panel shows "Is read and stored" and not each step | The [live connection](live-connection.md) does not open. The browser shows the status in its tools for developers. 400: the proxy does not send `Upgrade` and `Connection`. 403: the log says whether the server refused the address of the page. |
| A visitor sometimes gets the error 502 | The proxy keeps silent connections for 3 minutes or longer, see [Connections](#connections). |
| All failed attempts in the log have the address of the proxy | The proxy is not in `PAPERLESS_TRUSTED_PROXIES`, or it sends no `X-Forwarded-For`. In the first case the log says once for each address that its header has no effect. |

The log has at most 20 lines in a minute for refused hosts and 20 for refused pages, and after a start it names at most 100 unknown addresses, 100 listed ones that count as a client and 100 that count as a second proxy. So a program that sends many wrong requests does not fill the disk.
