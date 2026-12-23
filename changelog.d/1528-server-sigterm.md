- **Servers stop cleanly in containers:** the parts server and the project server now
  finish their running requests and exit on SIGTERM as on Ctrl+C, so `docker stop`,
  `podman stop` and systemd no longer wait 10 seconds and then kill them.
