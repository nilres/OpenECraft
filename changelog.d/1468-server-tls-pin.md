- **Self-signed server certificates trusted on first use:** at the first connection to a
  project or parts server with a self-signed certificate, or one of a company's own
  authority, the editor and the parts manager show its code (`AB12-CD34-EF56-7890-1122-3344`) to
  compare with the one the server logged; *Trust* pins the certificate for that address.
  The command line refuses with the code and takes `--trust <code>` or
  `OPENECRAFT_TRUST`. A changed certificate is refused with the old and the new code; pins
  are listed and removed under *Settings › Servers › Advanced › Trusted certificates*.
  Only servers the user enters ask; the updates and the public services built into the
  programs always need a certificate of a public authority. `--trust` counts for the
  servers named beside it, and the programs of a user share the pins.
