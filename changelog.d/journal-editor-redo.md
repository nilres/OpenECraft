- **Changes kept when another program changes the same file:** when a git pull, a text editor
  or another program changed a file of the open project folder, the editor reads the project
  again and makes your changes since the last write on it again, instead of leaving them out
  of the file. Your steps can still be undone. Where both changed the same value, the
  conflicts of the operation journal ask which one wins, at the next opening too when you
  close the project first. While such a file cannot be read, your changes stay in the
  operation journal and are written once it can.
