- **Servers behind a reverse proxy:** a client could avoid the slowdown of failed sign-ins
  by sending its own `CF-Connecting-IP` through a proxy of `trusted_proxies`. Both servers
  now read the client from one header, the last address of `X-Forwarded-For`, or from the one
  named by `--client-ip-header` (`client_ip_header`). A Cloudflare Tunnel directly in front
  of a server works as before; with another proxy between cloudflared and the server, set
  `client_ip_header = "CF-Connecting-IP"`.
