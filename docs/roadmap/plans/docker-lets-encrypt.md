# Plan: the containers behind HTTPS with existing Let's Encrypt certificates

How to host the four images (parts server, project server, web editor, website) on one Linux host that already has
certificates of Let's Encrypt, with Docker Compose or with Podman. No roadmap item; it follows issue #1468 (HTTPS of the servers, #1502) and stands
beside [5.5](../phase-5-co-authoring.md#5-5), which is about single sign-on. Cited code is `master` at `8107dd0e9`.

**State 2026-12-23:** written, nothing on a server changed. The files below ran together on a test computer (see
[What was tested](#what-was-tested)). `example.com` stands for the real names; keep real names, addresses and secrets
out of this file.

## Recommendation

**Keep nginx on the host as the only place with the certificate, and keep the containers on plain HTTP on
`127.0.0.1`.** Do not use the servers' own HTTPS here.

```text
 browser, editor, parts manager, command line
        |  https://…:443            http://…:80 (ACME challenge, else 308 to https)
        v
 +----------------------- host ------------------------------------------+
 |  nginx  <-- /etc/letsencrypt/live/example.com  <-- certbot (timer)    |
 |    |         fullchain.pem, privkey.pem            deploy hook: reload|
 |    |  plain HTTP, 127.0.0.1 only                                      |
 |    +-- example.com          -> 127.0.0.1:8088  website                |
 |    +-- editor.example.com   -> 127.0.0.1:8080  editor-web             |
 |    +-- parts.example.com    -> 127.0.0.1:8090  parts-server    /data  |
 |    +-- projects.example.com -> 127.0.0.1:8091  project-server  /data  |
 |        (container network 172.30.91.0/24)                             |
 +-----------------------------------------------------------------------+
```

| | nginx on the host (recommended) | nginx or Caddy in a container | HTTPS of the servers themselves |
| --- | --- | --- | --- |
| Web editor and website | covered | covered | not covered: their images speak HTTP only, so a proxy is needed anyway |
| Port 443 for four names | yes | yes | no: one port per server, or a proxy |
| Renewed certificate | reload, no connection lost | certificate mounted, reload through `exec`; Caddy normally fetches its own | restart of both servers: `tls::load` runs once, at the start |
| Private key | read by nginx's root process, stays on the host | mounted into one container | needs a copy the user of the image (uid 1000) can read |
| HSTS, redirect, sizes, log | one place | one place | not offered by the servers |
| Change from an nginx that runs already | small | the proxy is replaced | large |

The servers' own HTTPS is for a single server on a company network without a proxy.
[Below](#if-a-server-has-to-use-its-own-https) is what it needs.

## What every setup has to do

People host the images in different ways. Whatever runs the containers and whatever proxy stands in front, these
points come from the code of the images and hold everywhere; the files below are one way to meet them.

| Point | What to do | Why |
| --- | --- | --- |
| Plain ports | 8090, 8091 and 8080 of the images reach the proxy only: published on `127.0.0.1`, or not at all when the proxy is a container on the same network | Tokens and passwords cross them unencrypted |
| Client address | `trusted_proxies` in both `.toml` files names the address the **container** sees the proxy at ([table](#the-address-of-the-proxy)) | Otherwise all visitors share one counter of failed sign-ins (`auth::throttle`): 30 failures of anybody slow down everybody |
| `CF-Connecting-IP` | The proxy removes it from requests, unless it is Cloudflare's | It wins over `X-Forwarded-For` (`auth::headers`, `ClientIp`): a client could invent an address for every guess and never be slowed down. Do this before `trusted_proxies` |
| `X-Forwarded-For` | Set to the client's address by the proxy; the last entry counts | |
| Sizes | Parts server 32 MB, `/api/v1/uploads` `max_upload_gb` (10), project server 256 MB | nginx allows 1 MB by default |
| Time | Allow answers of some minutes; no WebSocket, no event stream | Backup, compact and imports |
| Stop signal | SIGINT, at least 60 s | The servers wait for Ctrl+C only; SIGTERM of `docker stop`, `podman stop` and systemd ends in a kill after 10 s |
| Data | The volume `/data` of each server, writable for uid 1000 | The pages (nginx images) keep nothing |
| HTTPS | HSTS and the redirect from port 80 are the proxy's | No image sends HSTS |
| Version | A release tag, not `latest` or `edge` | |

Further:

- **CORS needs no setting.** Both servers allow every origin; they use bearer tokens, not cookies.
- **Addresses users enter:** `https://parts.example.com` and `https://projects.example.com`, without a port, also
  inside the LAN. An IP address or a container's name fails: the certificate does not name it, and clients since
  #1502 refuse `http://` to other computers. The web editor gets both from `OPENECRAFT_PARTS_SERVER_URL` and
  `OPENECRAFT_PROJECT_SERVER_URL`; they must be `https://`, a page over HTTPS cannot call `http://`.
- **One name instead of four** works as well: `/parts`, `/projects` and `/editor` with `OPENECRAFT_BASE_PATH` and
  `OPENECRAFT_PROJECT_BASE_PATH` ([installation](../../installation.md#docker-image-of-the-web-editor)).
- **HSTS without `includeSubDomains` and `preload`:** other names of the domain may not have HTTPS.
- **Sessions** of the project server survive a reload of the proxy; a restart of the server ends them.
- **The log of the website image** shortens the visitor's address, but behind a proxy the proxy's log counts. The
  nginx file below shortens it too; nginx's error log still has whole addresses, which the privacy notice of the
  operator (`OPENECRAFT_LEGAL_PRIVACY`) should say.

### The address of the proxy

`trusted_proxies` takes single addresses, no ranges, and has no environment variable. Measured with a connection to the
port on `127.0.0.1`:

| Containers | The server sees | So |
| --- | --- | --- |
| Docker, network with a fixed gateway | the gateway, `172.30.91.1` | as in the files below |
| Podman as root, own network | the gateway, `172.30.91.1` | the same |
| Podman without root, own network | **the container's own address** | fixed `IP=` per container, and that address in its `.toml`: `172.30.91.10` for the parts server, `172.30.91.11` for the project server |
| Proxy in a container on the same network | the proxy's address | a fixed address for the proxy, and that one |

Others: enter a wrong password six times on one device and then once on another (step 5). When both are told to wait,
the address is wrong.

### How the certificate is renewed

| Challenge of certbot (`authenticator`) | Needs |
| --- | --- |
| `dns-<provider>` | Nothing on port 80; the ACME block below can go. The file with the DNS token is `chmod 600` and the token may change this zone only |
| `manual` (DNS record set by hand) | **Does not renew by itself** without `manual_auth_hook`: change to a plugin of the DNS provider before the certificate ends |
| `nginx` | Nothing more |
| `webroot` | The folder of `webroot_path` as `root` of the ACME block |
| `standalone` | Cannot work beside a running proxy: change to `webroot` |

In every case nginx has to be reloaded afterwards, which the deploy hook does.

## The files

### Settings of the servers

The same for Docker and Podman; for Podman without root with the address of the table above.

`parts-server.toml`:

```toml
bind = "0.0.0.0:8090"
data = "/data/parts-db.sqlite"
# The nginx of the host, as the container sees it: the gateway of the container network.
trusted_proxies = ["172.30.91.1"]
# No tls_cert, tls_key or tls_self_signed: nginx does the encryption.
```

`project-server.toml` (`web = true` when the web page is to stay; leave it out otherwise):

```toml
bind = "0.0.0.0:8091"
data = "/data"
web = true
# The nginx of the host, as the container sees it: the gateway of the container network.
trusted_proxies = ["172.30.91.1"]
# No tls_cert, tls_key or tls_self_signed: nginx does the encryption.
```

### Variant A: Docker Compose

In one folder such as `/opt/openecraft`: the two `.toml` files, `compose.yaml`
([of the repository](../../../installer/docker/compose.yaml), unchanged) and two more.

`compose.site.yaml`:

```yaml
# Added to compose.yaml of the repository (COMPOSE_FILE in .env): what a public server
# behind the nginx of the host needs. The ports stay on 127.0.0.1 (compose.yaml).
x-logging: &logging
  logging:
    driver: json-file
    options: { max-size: 10m, max-file: "5" }

services:
  parts-server:
    <<: *logging
    # The server stops cleanly on SIGINT only; Docker's SIGTERM ends in a kill after 10 s.
    stop_signal: SIGINT
    stop_grace_period: 60s
    volumes:
      - ./parts-server.toml:/etc/openecraft/parts-server.toml:ro
    healthcheck:
      test: ["CMD", "bash", "-c", "exec 3<>/dev/tcp/127.0.0.1/8090"]
      start_period: 5m
      start_interval: 2s

  project-server:
    <<: *logging
    stop_signal: SIGINT
    stop_grace_period: 60s
    volumes:
      - ./project-server.toml:/etc/openecraft/project-server.toml:ro
    healthcheck:
      test: ["CMD", "bash", "-c", "exec 3<>/dev/tcp/127.0.0.1/8091"]
      start_period: 5m
      start_interval: 2s

  editor-web:
    <<: *logging
    healthcheck: &page
      test: ["CMD", "wget", "-q", "-O", "/dev/null", "http://127.0.0.1:8080/"]
      start_period: 5m
      start_interval: 2s

  website:
    <<: *logging
    healthcheck: *page

networks:
  default:
    # A fixed gateway: the address the servers see the nginx of the host at, named in
    # trusted_proxies of both .toml files. Take a range nothing else on the host uses.
    ipam:
      config:
        - subnet: 172.30.91.0/24
          gateway: 172.30.91.1

volumes:
  # The volumes that exist already; a wrong name stops the start instead of starting empty.
  parts:
    external: true
    name: ${OPENECRAFT_PARTS_VOLUME:?name of the volume of the parts server}
  projects:
    external: true
    name: ${OPENECRAFT_PROJECTS_VOLUME:?name of the volume of the project server}
```

`.env` (`chmod 600`, never in a repository):

```bash
COMPOSE_PROJECT_NAME=<from docker compose ls>
COMPOSE_FILE=compose.yaml:compose.site.yaml
# A release, never latest or edge: an update is a change of this line.
OPENECRAFT_TAG=<the version that runs today>
OPENECRAFT_PARTS_VOLUME=<from docker volume ls>
OPENECRAFT_PROJECTS_VOLUME=<from docker volume ls>

OPENECRAFT_TOKEN=<secret>
OPENECRAFT_PROJECT_TOKEN=<secret>

# The addresses as the browser reaches them.
OPENECRAFT_SITE_URL=https://example.com/
OPENECRAFT_EDITOR_SITE_URL=https://editor.example.com/
OPENECRAFT_EDITOR_URL=https://editor.example.com/
OPENECRAFT_PARTS_SERVER_URL=https://parts.example.com
OPENECRAFT_PROJECT_SERVER_URL=https://projects.example.com
# And the OPENECRAFT_LEGAL_… variables of today's setup.
```

### Variant B: Podman

Containers started with `podman run` do not come back after a restart of the host by themselves. systemd units
(Quadlet, Podman 5.2 or newer) do, and keep the options in files. As root they are in `/etc/containers/systemd/`, the
settings in `/etc/openecraft/`.

`openecraft.network`:

```ini
[Network]
NetworkName=openecraft
Subnet=172.30.91.0/24
Gateway=172.30.91.1
```

`openecraft-parts.container`:

```ini
[Unit]
Description=OpenECraft parts server

[Container]
ContainerName=openecraft-parts
Image=ghcr.io/nilres/openecraft-parts-server:<version>
Network=openecraft.network
IP=172.30.91.10
PublishPort=127.0.0.1:8090:8090
EnvironmentFile=/etc/openecraft/parts.env
Volume=<volume of the parts server>:/data
Volume=/etc/openecraft/parts-server.toml:/etc/openecraft/parts-server.toml:ro
# The server stops cleanly on SIGINT only; SIGTERM ends in a kill after 10 s.
StopSignal=SIGINT
StopTimeout=60

[Service]
Restart=always
TimeoutStartSec=10m
TimeoutStopSec=90

[Install]
WantedBy=multi-user.target
```

`openecraft-projects.container`:

```ini
[Unit]
Description=OpenECraft project server

[Container]
ContainerName=openecraft-projects
Image=ghcr.io/nilres/openecraft-project-server:<version>
Network=openecraft.network
IP=172.30.91.11
PublishPort=127.0.0.1:8091:8091
EnvironmentFile=/etc/openecraft/projects.env
Volume=<volume of the project server>:/data
Volume=/etc/openecraft/project-server.toml:/etc/openecraft/project-server.toml:ro
# The server stops cleanly on SIGINT only; SIGTERM ends in a kill after 10 s.
StopSignal=SIGINT
StopTimeout=60

[Service]
Restart=always
TimeoutStartSec=10m
TimeoutStopSec=90

[Install]
WantedBy=multi-user.target
```

`openecraft-editor.container`:

```ini
[Unit]
Description=OpenECraft web editor

[Container]
ContainerName=openecraft-editor
Image=ghcr.io/nilres/openecraft-web:<version>
Network=openecraft.network
IP=172.30.91.12
PublishPort=127.0.0.1:8080:8080
EnvironmentFile=/etc/openecraft/pages.env
Environment=OPENECRAFT_SITE_URL=https://editor.example.com/

[Service]
Restart=always
TimeoutStartSec=10m

[Install]
WantedBy=multi-user.target
```

`openecraft-website.container`:

```ini
[Unit]
Description=OpenECraft website

[Container]
ContainerName=openecraft-website
Image=ghcr.io/nilres/openecraft-website:<version>
Network=openecraft.network
IP=172.30.91.13
PublishPort=127.0.0.1:8088:8080
EnvironmentFile=/etc/openecraft/pages.env
Environment=OPENECRAFT_SITE_URL=https://example.com/

[Service]
Restart=always
TimeoutStartSec=10m

[Install]
WantedBy=multi-user.target
```

`/etc/openecraft/` (`chmod 700`) holds the two `.toml` files (`chmod 644`), `parts.env` with `OPENECRAFT_TOKEN=…`,
`projects.env` with `OPENECRAFT_PROJECT_TOKEN=…` (both `chmod 600`) and `pages.env`. The `OPENECRAFT_LEGAL_…` variables
go into all three. Values are written without quotes.

```bash
OPENECRAFT_EDITOR_URL=https://editor.example.com/
OPENECRAFT_PARTS_SERVER_URL=https://parts.example.com
OPENECRAFT_PROJECT_SERVER_URL=https://projects.example.com
```

**Without root** (the volumes belong to a user): the units are in `~/.config/containers/systemd/` of that user, with
`WantedBy=default.target` and paths in the home folder instead of `/etc/openecraft`. All commands are
`systemctl --user …` and `podman …` without `sudo`, and `sudo loginctl enable-linger <user>` starts them at boot. Mind the
address of the proxy in the `.toml` files. On systems with SELinux the mounted files need `:ro,Z`.

### nginx

On the host for both variants, 1.25.1 or newer because of `http2 on`. `/etc/nginx/snippets/openecraft-tls.conf`:

```nginx
ssl_certificate     /etc/letsencrypt/live/example.com/fullchain.pem;
ssl_certificate_key /etc/letsencrypt/live/example.com/privkey.pem;
ssl_protocols TLSv1.2 TLSv1.3;
ssl_session_cache shared:openecraft:10m;
ssl_session_timeout 1d;
ssl_session_tickets off;
# Five minutes at first; 31536000 when everything has worked for some weeks.
add_header Strict-Transport-Security "max-age=300" always;
```

`/etc/nginx/snippets/openecraft-proxy.conf`:

```nginx
proxy_http_version 1.1;
proxy_set_header Host $host;
proxy_set_header X-Forwarded-Host $host;
proxy_set_header X-Forwarded-Proto $scheme;
# Replaced, not appended to: what the client sent does not count.
proxy_set_header X-Forwarded-For $remote_addr;
# The servers believe this header of a trusted proxy first: a client must not set it.
proxy_set_header CF-Connecting-IP "";
proxy_connect_timeout 5s;
```

`/etc/nginx/sites-available/openecraft.conf`, linked into `sites-enabled`:

```nginx
# The access log names a network, not a person, as the log of the website image does.
map $remote_addr $openecraft_visitor {
    ~^(?<net>\d+\.\d+\.\d+)\.\d+$ $net.0;
    ~^(?<net>[0-9a-fA-F]+:[0-9a-fA-F]*:[0-9a-fA-F]*): $net::;
    default 0.0.0.0;
}
log_format openecraft '$openecraft_visitor - - [$time_local] "$request" $status $body_bytes_sent "$http_referer" "$http_user_agent" $host $request_time';

# Port 80: the challenge of Let's Encrypt, everything else to HTTPS. Every name of the
# certificate is listed here.
server {
    listen 80;
    listen [::]:80;
    server_name example.com www.example.com editor.example.com parts.example.com projects.example.com;
    access_log /var/log/nginx/openecraft.log openecraft;
    location ^~ /.well-known/acme-challenge/ {
        root /var/www/letsencrypt;
        default_type text/plain;
    }
    location / {
        return 308 https://$host$request_uri;
    }
}

server {
    listen 443 ssl;
    listen [::]:443 ssl;
    http2 on;
    server_name www.example.com;
    include snippets/openecraft-tls.conf;
    access_log /var/log/nginx/openecraft.log openecraft;
    return 308 https://example.com$request_uri;
}

# Website
server {
    listen 443 ssl;
    listen [::]:443 ssl;
    http2 on;
    server_name example.com;
    include snippets/openecraft-tls.conf;
    access_log /var/log/nginx/openecraft.log openecraft;
    location / {
        include snippets/openecraft-proxy.conf;
        proxy_pass http://127.0.0.1:8088;
    }
}

# Web editor
server {
    listen 443 ssl;
    listen [::]:443 ssl;
    http2 on;
    server_name editor.example.com;
    include snippets/openecraft-tls.conf;
    access_log /var/log/nginx/openecraft.log openecraft;
    location / {
        include snippets/openecraft-proxy.conf;
        proxy_pass http://127.0.0.1:8080;
    }
}

# Parts server
server {
    listen 443 ssl;
    listen [::]:443 ssl;
    http2 on;
    server_name parts.example.com;
    include snippets/openecraft-tls.conf;
    access_log /var/log/nginx/openecraft.log openecraft;
    # The server takes 32 MB (MAX_BODY) and answers larger requests itself.
    client_max_body_size 33m;
    location / {
        include snippets/openecraft-proxy.conf;
        # Backup, compact and imports of catalogs take long.
        proxy_read_timeout 15m;
        proxy_pass http://127.0.0.1:8090;
    }
    # EDZ archives: up to max_upload_gb (10), passed on as they arrive.
    location = /api/v1/uploads {
        include snippets/openecraft-proxy.conf;
        client_max_body_size 10g;
        proxy_request_buffering off;
        proxy_read_timeout 15m;
        proxy_send_timeout 15m;
        proxy_pass http://127.0.0.1:8090;
    }
}

# Project server
server {
    listen 443 ssl;
    listen [::]:443 ssl;
    http2 on;
    server_name projects.example.com;
    include snippets/openecraft-tls.conf;
    access_log /var/log/nginx/openecraft.log openecraft;
    # A project is saved whole: the server takes 256 MB (MAX_BODY).
    client_max_body_size 257m;
    location / {
        include snippets/openecraft-proxy.conf;
        proxy_read_timeout 5m;
        proxy_pass http://127.0.0.1:8091;
    }
}
```

Further names of the certificate (`www.editor.example.com`, …):

- Add each to the server on port 80 and to the server on 443 it belongs to.
- **Do not redirect a second name of the web editor**, list it as a further `server_name`. Browsers keep its projects per address, so projects saved under
  `www.editor.…` would be out of reach under `editor.…`.
- Do not redirect a second name of a server either: clients drop the sign-in when a redirect changes the host.

`/etc/letsencrypt/renewal-hooks/deploy/openecraft-nginx` (`chmod 755`), run by certbot after every successful renewal:

```sh
#!/bin/sh
set -e
nginx -t
systemctl reload nginx
```

### Other proxies

Any proxy that meets [the table](#what-every-setup-has-to-do) will do. Caddy fetches and renews the certificates itself
and needs no certbot, so it suits a new host rather than one with certificates. A whole `Caddyfile`:

```text
(servers) {
	header Strict-Transport-Security "max-age=300"
	reverse_proxy {args[0]} {
		# The servers believe this header first: a client must not set it.
		header_up -CF-Connecting-IP
	}
}
example.com {
	import servers 127.0.0.1:8088
}
www.example.com {
	redir https://example.com{uri} 308
}
editor.example.com {
	import servers 127.0.0.1:8080
}
parts.example.com {
	import servers 127.0.0.1:8090
}
projects.example.com {
	import servers 127.0.0.1:8091
}
```

Traefik, nginx proxy manager and the proxy of a NAS are not tested here. Look for the two settings they seldom have by
default: removing `CF-Connecting-IP` and the size of requests. With a Cloudflare Tunnel the header is right and stays.
A proxy on **another machine** needs an encrypted way to the containers (WireGuard, or the
[servers' own HTTPS](#if-a-server-has-to-use-its-own-https)); do not open the plain ports to the network for it.

## Steps

Each step stands alone; stop after any of them. Only step 4 interrupts the services: the servers for
seconds, the website for a minute or more, because its image rewrites all pages before nginx starts.

### 1. Look, change nothing

```bash
sudo certbot --version; sudo certbot certificates
sudo grep -HE '^(authenticator|installer|webroot_path|deploy_hook|renew_hook|post_hook)' /etc/letsencrypt/renewal/*.conf
systemctl list-timers | grep -i certbot; ls /etc/cron.d
sudo nginx -v; sudo nginx -T > ~/nginx-before.txt
sudo ss -tlnp; ip route
```

Docker:

```bash
docker version --format '{{.Server.Version}}'; docker compose ls; docker ps; docker volume ls
docker inspect -f '{{.Name}} {{range .Mounts}}{{.Name}} {{.Source}}->{{.Destination}} {{end}}' $(docker ps -q)
```

Podman, as the user who started the containers **and** with `sudo` (each has containers and volumes of its own):

```bash
podman --version; podman ps -a; podman volume ls; systemctl list-units --all | grep -i podman
podman inspect -f '{{.Name}} {{range .Mounts}}{{.Name}} {{.Source}}->{{.Destination}} {{end}}' $(podman ps -q)
umask 077; podman inspect -f '{{.Config.CreateCommand}}' $(podman ps -q) > ~/podman-run-before.txt
```

The last file holds the `podman run` commands of today **with their tokens**: keep it private, it is the way back.

Check: ports 8080, 8088, 8090 and 8091 listen on `127.0.0.1` only (Docker 28 or newer: older versions let the
neighbours in the network reach such ports). `172.30.91.0/24` is in no route. Note the version of the images, the volumes and
the compose project. A server without a volume in the list keeps its data in the container: copy `/data` out before
anything else. The authenticator says which row of [the table](#how-the-certificate-is-renewed) holds.

### 2. Back up, and test the renewal as it is

```bash
sudo tar czf ~/etc-before.tgz /etc/nginx /etc/letsencrypt && sudo chmod 600 ~/etc-before.tgz
sudo certbot renew --dry-run
```

With `authenticator = manual`, stop here and change to a DNS plugin first. The archive holds the private key: keep it on the host or encrypt it. Then back up the volumes ([Backups](#backups)).

Check: the dry run succeeds for **every** name; one name that fails stops the renewal of the whole certificate. If it
fails, repair this first.

### 3. nginx

Put the three nginx files in place with the real names, unlink the old site files, then:

```bash
sudo mkdir -p /var/www/letsencrypt      # not for DNS
sudo nginx -t && sudo systemctl reload nginx
```

Check, for every name:

```bash
curl -sI http://parts.example.com/ | grep -iE '^HTTP|location'      # 308, https://
curl -sI https://parts.example.com/ | grep -iE '^HTTP|strict'       # 200, max-age=300
sudo certbot renew --dry-run
```

Way back: link the old site files again, `nginx -t`, reload. HSTS is at five minutes for this reason.

### 4. Containers

Do not change the version in the same step: the tag is what runs today. Fill in the files.

**Docker Compose:**

```bash
cd /opt/openecraft
docker compose config -q                 # complains about missing values
docker compose pull
# in the folder of today's setup; never with -v, which deletes the data
docker compose down
cd /opt/openecraft && docker compose up -d --wait
```

Containers started with `docker run` are stopped and renamed instead of `down`, which keeps them for the way back.
Way back: `docker compose down` here, `docker compose up -d` in the old folder.

**Podman:**

```bash
sudo /usr/libexec/podman/quadlet -dryrun > /dev/null    # complains about mistakes in the units
sudo podman pull ghcr.io/nilres/openecraft-parts-server:<version>    # and the other three
sudo podman update --restart=no <old containers>        # or they take the ports at the next boot
sudo podman stop -t 60 <old containers>
sudo systemctl daemon-reload
sudo systemctl start openecraft-parts openecraft-projects openecraft-editor openecraft-website
```

The old containers stay, stopped. Units made earlier with `podman generate systemd` are disabled as well. Way back:
`systemctl stop` the four, remove the unit files, `daemon-reload`, `podman start` the old containers. When all is well
for some weeks, `podman rm` them, without `-v`.

Check, both: four containers run with ports on `127.0.0.1` only; the log of each server has `client addresses of
requests from … are taken from …` and the parts server the number of parts of before; the projects are listed. The
volumes are the old ones, so the way back finds its data. `docker compose restart project-server` or `systemctl restart
openecraft-projects` takes a few seconds, not more than ten. With Podman, restart the host once at a quiet time.

### 5. Test as a user

1. Open the web editor, both servers are filled in; search a part, open and save a shared project.
2. The desktop editor and `openecraft-cli` with `https://parts.example.com` and *Require encryption* on.
3. Upload an EDZ file on the page of the parts server; save a project of more than 1 MB.
4. Enter a wrong password six times on one device: that device has to wait (429), another one signs in at once.
5. From a computer outside: `curl --max-time 5 http://<address of the host>:8090/` gets no answer; likewise 8091, 8080
   and 8088.

### 6. Renewal and its alarm

```bash
sudo certbot --help all | grep run-deploy-hooks    # older versions do not have it
sudo certbot renew --dry-run --run-deploy-hooks
sudo journalctl -u nginx --since -5min | grep -i reload
```

A dry run leaves the hooks out unless told so. Without the option, run the hook by hand once.

The dry run proves the challenge and the hook, not that visitors get the new certificate. A daily check of what nginx
really sends does, from another computer if possible; it covers a renewal without reload as well:

```sh
#!/bin/sh
# Fails if a name serves a certificate that ends within 10 days.
bad=0
for h in example.com www.example.com editor.example.com parts.example.com projects.example.com; do
    echo | openssl s_client -connect "$h:443" -servername "$h" -verify_hostname "$h" -verify_return_error 2>/dev/null \
        | openssl x509 -noout -checkend 864000 > /dev/null 2>&1 || { echo "certificate of $h: check it"; bad=1; }
done
exit $bad
```

Let its failure send a message (cron's `MAILTO`, a monitoring service); Let's Encrypt sends none.

**Lifetimes get shorter.** From 10 February 2027 Let's Encrypt issues certificates for
[64 days](https://letsencrypt.org/2026/10/07/64-day-certs.html) by default, in 2028 for 45. certbot 4.0 or newer renews
when a third of the lifetime is left; older versions 30 days before the end, which a 64-day certificate survives but
leaves less room at 45. Look for fixed numbers of days in own scripts and for cron jobs that run less than daily.

Way back: remove the hook; nginx keeps the certificate it has loaded until the next reload.

### 7. After some weeks

When a real renewal went through (`certbot certificates` and the check above show the new date), set HSTS to
`max-age=31536000` and reload. There is no quick way back from this one: browsers that saw it refuse `http://` for a
year. Correct with `max-age=0`, which works only over HTTPS.

## Operation

### Backups

The database has users, history and files, the folder `parts-db.parts` the parts: `GET /api/v1/backup` alone is not
everything. A copy of a running server can be torn, so the servers stop for it (seconds for small data):

```bash
cd /opt/openecraft; PARTS='<volume>'; PROJECTS='<volume>'    # as in .env
sudo install -d -m 700 /var/backups/openecraft; day=$(date +%F)
docker compose stop parts-server project-server
for v in "$PARTS" "$PROJECTS"; do
    docker run --rm -v "$v:/data:ro" -v /var/backups/openecraft:/backup docker.io/library/debian:bookworm-slim \
        tar czf "/backup/$v-$day.tar.gz" -C /data .
done
docker compose start --wait parts-server project-server
```

With Podman: `podman run`, and `systemctl stop` / `start openecraft-parts openecraft-projects` around it.

Copy the archives to another machine, with `.env`, the `.toml` files and `/etc/nginx`. They hold password hashes and
projects: encrypt them. Certificates need no backup beyond step 2, certbot can fetch new ones. Restore one archive into
an empty volume once, before it is needed.

### Updating the images

1. Read the release notes, make a backup.
2. Set `OPENECRAFT_TAG` in `.env`, `docker compose pull`, `docker compose up -d --wait`.
   Podman: the tag in the four `Image=` lines, `podman pull`, `systemctl daemon-reload`, `systemctl restart` of the four.
3. Repeat the checks 1 and 2 of step 5.

Way back: the old tag **and** the volumes of the backup. A newer server may have rewritten its data, and that an older
one reads it is not tested. Do not use `edge`: on 2026-12-23 it was older than release 0.1.7.

## If a server has to use its own HTTPS

- It needs an image with #1502. Neither 0.1.7 nor `edge` of 2026-12-23 has it, and an older image **ignores**
  `OPENECRAFT_TLS_CERT` without a word and speaks plain HTTP. The log has to say `listening on https://`.
- Mounting `/etc/letsencrypt/live/example.com` alone fails: its files are links into `../../archive`. Mounting all of
  `/etc/letsencrypt` fails too: uid 1000 may not read the key. Do not loosen the rights of that folder.
- So a deploy hook copies `fullchain.pem` (not `cert.pem`: clients need the intermediate certificate) and the key, and
  restarts the servers, because the certificate is read at the start only:

```sh
#!/bin/sh
set -e
d=/opt/openecraft/tls
install -d -m 755 "$d"
install -m 644 "$RENEWED_LINEAGE/fullchain.pem" "$d/fullchain.pem"
install -o 1000 -m 600 "$RENEWED_LINEAGE/privkey.pem" "$d/privkey.pem"
cd /opt/openecraft && docker compose restart parts-server project-server
# Podman: systemctl restart openecraft-parts openecraft-projects
```

- Podman without root maps uid 1000 of the image to another number on the host: `podman unshare chown 1000` the key.
- Mount the folder `tls`, not the two files: a mounted file stays the old one when it is replaced.
- The health checks above only open the port and work with HTTPS too; `check-server.sh` asks over `http://` and does not.

## What was tested

On 2026-12-23 with Docker 29.2 in WSL, the images of release 0.1.7, nginx 1.28 (as root on the host network) and a
throwaway self-signed certificate in the folders of certbot:

- The compose files merge and all four containers get healthy; the ports answer on `127.0.0.1` only.
- Redirect, ACME path, HTTP/2, HSTS, Brotli of the WebAssembly, `config.js` of the editor and the CORS answer.
- Six failed sign-ins with a changing `CF-Connecting-IP`: 429 through nginx, while another client is not slowed down.
  Straight to the port, past nginx, the same trick is never slowed down.
- An upload of 40 MB arrives; 40 MB to another path of the parts server gets 413.
- A replaced certificate is served after the reload of nginx and not before.
- Stopping: 10.8 s and a kill (exit code 137) with Docker's signal, under 2 s and exit code 0 with SIGINT. The same with Podman.
- Podman 5.7 (the version of Ubuntu 26.04) in a container: the address of the proxy with and without root; the units
  as root start, answer, come back after a crash, stop cleanly and keep the counters of two clients apart. A health
  check with `Notify=healthy` left them waiting although they answered, so the units have none.
- The `Caddyfile` with certificates of its own: redirect, HSTS, the same test of failed sign-ins.
- The backup commands with Docker; both ways to mount `/etc/letsencrypt` that fail.

Not tested: certbot itself and its hooks, the units without root, the way back to an older version, and the HTTPS of the servers (#1502 was
merged without a build; read in the code only).

## Follow-up changes in the repository

Small and independent, most useful first:

1. **Servers stop on SIGTERM** (`parts-server/src/main.rs`, `project-server/src/main.rs`): today every `docker stop`,
   `podman stop` and systemd stop kills them. Until then `STOPSIGNAL SIGINT` in the Dockerfile, which helps every way of hosting.
2. **`CF-Connecting-IP` only when asked for** (`auth::headers`): behind nginx or Caddy as documented today, with
   `trusted_proxies` set, a client can avoid the throttle. A setting for the header, or `X-Forwarded-For` unless
   Cloudflare is configured; until then a warning in both example files.
3. **Ship the files of this plan**: `compose.site.yaml`, the Podman units and the nginx site in `installer/`, a section in
   `docs/installation.md` and its three translations, a check of `docker compose config`, the units and `nginx -t` in CI.
4. **`compose.yaml` passes no `OPENECRAFT_PROJECT_WEB`**, and `trusted_proxies` has no variable and takes no ranges.
5. **Old statements**: `SECURITY.md` ("The servers speak plain HTTP"), `docs/access-control.md` ("Neither server speaks
   TLS") with its translations, and the header of `compose.yaml`.
6. **Images with #1502**: build and test `master`, then publish; `edge` is a month old.
7. **`check-server.sh` with HTTPS** (`tls_self_signed`), and a `HEALTHCHECK` in the images.
8. **Reload of a renewed certificate** without a restart, for servers with their own HTTPS. Not needed here.
9. **Website image starts slowly**: `website-site.sh` rewrites every page before nginx listens, 50 s and more on the test
   computer, at every start.
10. Pinning of self-signed certificates in the clients: the second part of #1468. Not needed here.
