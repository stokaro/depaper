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
| `PAPERLESS_URL` | The public address, with the protocol and without a path. It is an allowed host, and its pages may use the API with a session. |
| `PAPERLESS_ALLOWED_HOSTS` | More host names, with commas between them, without a protocol and a port. `.example.com` stands for the domain and all its subdomains, and `*` for every name. |
| `PAPERLESS_TRUSTED_PROXIES` | The IP addresses of your proxies, or networks such as `172.20.0.0/16`. Host names have no effect. |
| `PAPERLESS_ALLAUTH_TRUSTED_PROXY_COUNT` | How many proxies add an address to `X-Forwarded-For`. The default is the length of the list above, so set it to `1` for one proxy in a list of several networks. |
| `PAPERLESS_ALLAUTH_TRUSTED_CLIENT_IP_HEADER` | A header in which your proxy writes the address of the client, for example `X-Real-IP`. Your proxy must replace a header that the client sends. |
| `PAPERLESS_PROXY_SSL_HEADER` | The header that says whether the client uses HTTPS, and the value that means yes. |
| `PAPERLESS_USE_X_FORWARD_HOST` | `true` if the proxy changes `Host` and writes the original into `X-Forwarded-Host` |
| `PAPERLESS_USE_X_FORWARD_PORT` | `true` if the public port is only in `X-Forwarded-Port` |
| `PAPERLESS_FORCE_SCRIPT_NAME` | The path in front of all addresses |
| `PAPERLESS_STATIC_URL` | Another path for the static files. An address on another server has no effect, because Depaper delivers these files itself. |
| `PAPERLESS_COOKIE_PREFIX` | The start of the cookie names. Two installations on one host name need different ones, because browsers send cookies to both. |
| `PAPERLESS_COOKIE_SECURE` | `true` marks the cookies so that browsers send them only over HTTPS |
| `PAPERLESS_CSRF_TRUSTED_ORIGINS` | Other origins whose pages may change something with a session, for example `https://portal.example.com` |
| `PAPERLESS_CORS_ALLOWED_HOSTS` | Other origins whose scripts may read answers. The default is empty. |

## Which headers count

One middleware decides for each request who the client is and which address it used. Everything else in the server asks for its result: the log, the limits, the links and the check of `Origin`.

- **With `PAPERLESS_TRUSTED_PROXIES`**, the headers of a proxy count only when the connection comes from this list.
- **Without it**, `X-Forwarded-For` never counts. The settings that name a header still work, because existing installations rely on them. Then everybody who can reach Depaper directly can choose them, also the address in the log, and there is a warning at the start. The limits use the address of the connection.
- `X-Forwarded-For` is read from the right end, so an entry that a visitor adds has no effect.
- The host from the headers must be an allowed one, like the one in `Host`.

Do not open the port of Depaper to visitors when a proxy stands in front of it.

If the proxy is not in the list, Depaper sees only its address, and all users count as one:

- Everybody together has 5 requests for a token in a minute. Somebody who sends wrong ones all the time takes them from the others.
- A filter such as fail2ban blocks the proxy, and by that everybody.
- With many wrong passwords, a sign-in takes some seconds, because only the names of the accounts take turns. The queue has 64 places for each check that runs at the same time. A program that keeps more requests than that open can use them all, and then others get the answer 503. This stops everybody if each request has another name, and only one user if all requests have the name of this user.

An API token that an app has already works in all these cases.

## nginx

nginx sends the headers of a visitor on. It has to replace each header that Depaper reads.

```nginx
server {
  listen 443 ssl;
  server_name docs.example.com;

  location / {
    proxy_pass http://depaper:8000;
    proxy_set_header Host $http_host;
    proxy_set_header X-Forwarded-Proto $scheme;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
  }
}
```

Set `X-Forwarded-Host`, `X-Forwarded-Port` or the header of the client address in the same way if one of your settings uses it.

For a path, use `location /paperless/`. The path stays in the request with `proxy_pass http://depaper:8000;`, and nginx removes it with `proxy_pass http://depaper:8000/;`. Both work.

## Traefik

Traefik sets `X-Forwarded-Host`, `X-Forwarded-Proto` and `X-Forwarded-For` itself and ignores the ones of a visitor.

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

Caddy sets the same headers itself.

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
| Status 400, "This server has another name" | The host name is not allowed. Set `PAPERLESS_URL`, or add the name to `PAPERLESS_ALLOWED_HOSTS`. If the proxy changes `Host`, set `PAPERLESS_USE_X_FORWARD_HOST`. |
| "This page has another address than the server knows" | Depaper sees another address than the browser. Set `PAPERLESS_URL`. If you use more than one address, check `PAPERLESS_PROXY_SSL_HEADER`, and that the proxy is in `PAPERLESS_TRUSTED_PROXIES`. |
| "Your browser did not send the cookie of this page" | `PAPERLESS_COOKIE_SECURE` is on, and the browser uses HTTP. Or the browser refuses cookies. |
| Links to the next page of a list in the API start with `http://` | `PAPERLESS_PROXY_SSL_HEADER` is missing, or the proxy is not in `PAPERLESS_TRUSTED_PROXIES`. |
| All failed attempts in the log have the address of the proxy | The proxy is not in `PAPERLESS_TRUSTED_PROXIES`, or it sends no `X-Forwarded-For`. |
