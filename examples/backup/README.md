# `backup`

Copies a folder to another one, such as one on another disk, and the next time only what changed since then.

```sh
asterion run examples/backup -- ~/Documents /mnt/disk/Documents
asterion run examples/backup -- --help
```

A file has changed if its size or its date is another one than that of its copy, which gets the date of the file. With `--mirror`, what is no longer in the folder also goes from the copy. A folder that cannot be read is named at the end, and does not stop the rest. Two backups to the same folder never run at once.

The tests use files in memory: `asterion test examples/backup`.
