- **Repair of a damaged project folder in the editor (roadmap 3.17b):** when a project folder does not open because
  files are damaged or half-merged, the editor lists each file and what the repair makes of it from the backup and the
  history. *Repair project folder* copies the files it changes beside the folder, repairs them and opens the project;
  *Cancel* changes nothing. A folder another program has open is not repaired until it is closed there. Of a file with
  both sides of a merge, the repaired one has only that of this folder: the editor and `repair_project` (`half_merged`)
  say so. When the folder of the last session does not open, another project no longer replaces its copy unasked.
