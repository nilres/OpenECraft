- **The server's answer instead of "Broken pipe":** when the parts server refused
  a large upload (a wrong or missing access token, or a body larger than it takes),
  the command line and the editor reported "connection failed: Broken pipe" instead of
  the server's message, because the server answered before the body was sent and the
  client went on writing it. Requests with a body of 64 KB and more now wait for the
  server's go-ahead (`Expect: 100-continue`), and the parts server and the project
  server refuse a body that is announced too large before reading it, so the user sees
  "missing or wrong access token" or the size limit.
