- **Smaller PDF exports:** an image shown on several pages, such as the logo of a
  title block, is written into the PDF once and shared by the pages, and images and
  attached files are ASCII85 encoded instead of hex (1.25 instead of 2 characters a
  byte). A project of eight pages with a logo in its title block shrinks from 8.2 MB
  to 0.5 MB; the pages look the same.
