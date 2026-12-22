# 0038 — The Compiler Writes Container Images Itself

**Date:** 2026-12-22

## Context
A native program is one static file that needs nothing from a system (`0027`), so its container image needs no system either. Until now, everybody had to write a Dockerfile for that, know that TLS needs root certificates, and remember not to run as root.

## Choice
- **`asterion build --image`** writes the image (`[PKG-31]`). It is a flag of `build` and not a command, because it says in which form the result of a build is written.
- **One tar file that every tool reads.** It is the image layout of the Open Container Initiative, with the file `manifest.json` that `docker save` also writes. Docker with its older store of images, which an updated Docker keeps, and `crane` read only that file. It has room for one machine, so in an image for both it names the one for `linux/amd64`. For arm64 on such a Docker, build with `--target linux-arm64`.
- **Code of our own**, about 1,100 lines without tests: the settings, the files to take along, a writer for tar files, and a few JSON texts. No package is new, and no Docker, Dockerfile, or root is needed.
- **The layers are not compressed.** A program is 2 to 5 MB. A compressed layer would be about half of that, but it needs a library, and its bytes would change with the version of the library. Registries take layers as they are.
- **Two layers**: the files and certificates, which are the same for all machines and change rarely, and the executable.
- **The root certificates are those of the machine that builds**, as in the usual `COPY --from=<image> /etc/ssl/certs/ca-certificates.crt`. A native program reads the same places when it runs outside of an image (`0029`). The build says which file it took, and the file is part of `input` in `build.json`. *To update them*, update the certificates of the machine (`ca-certificates` on most systems) and build again. For the same image on every machine, keep a file in the repository and set `SSL_CERT_FILE` to it for the build. A machine whose list has certificates of a company puts them into the image as well.
- **The user is the number 65532**, which other images without a system use for "not root". Kubernetes can check a number, not a name, and no list of users is needed.
- **`environment` names variables without a value too**, in the form that Compose has. They are in a label, in `build.json`, and in the command that the build prints, so nobody has to read the program to start it.
- **The commit is named only if every file is committed.** Otherwise the image would claim to be of a commit that does not have its code. A file that Git ignores counts as one that is not committed.
- **Files whose names start with `.` stay out** unless `files` names them. A folder that is taken along whole would bring `.env` and `.git` without a word, and everybody who has the image can read them. `asterion dev` does not serve such files either. The build lists them, because a `.well-known` that is missing should not be a riddle.
- **A native build writes `build.json`** as well now, which `[PKG-19]` always asked for.

## Costs
- One flag, and a table `[image]` with four keys.
- Two machines with different certificates or start programs give different images. `build.json` shows it: `input` or `library` differs.
- An image without a shell cannot be looked into with `docker exec`. `docker debug` and `kubectl debug` bring their own tools.

## What we did not choose
- **Root certificates compiled into `asterion`** (`webpki-root-certs`), which would make them the same on every machine. Their licence is CDLA-Permissive-2.0, which `compiler/deny.toml` refuses. To allow a licence is the owner's choice (`0029`). A copy of Mozilla's list in the repository would avoid the check, not the question.
- **Pushing to a registry.** It needs a client for registries and their logins. `docker push`, `skopeo copy oci-archive:dist/shop.tar docker://...`, and `crane push` do it.
- **A file system from Alpine or "distroless".** It has files that no program of ours reads, and that need updates.
- **A key for the user, the labels, or the directory.** No program needs them.

## Reconsider if
- The owner allows CDLA-Permissive-2.0. Then the certificates can come from `webpki-root-certs`.
- Images get large enough for compression to matter.
- A program needs a file that a system would have, such as a table of time zones.
