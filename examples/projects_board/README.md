# projects_board

A page and its service in one project: accounts, a form whose checks both sides share, and a list of projects that stays current on every open page.

| Package | What it is |
|---|---|
| `board_api` | What the page can ask of the service, and the checks of a name, a password, and a title |
| `board_page` | The page, made of components of `examples/ui` |
| `board_service` | The service: accounts with a password or from a provider, sessions, and projects in one file, and the files of the page |

From the root of the repository:

```sh
asterion dev examples/projects_board
asterion test examples/projects_board
asterion build examples/projects_board
```

`asterion dev` keeps the data in `examples/projects_board/board.json`, or in the file that `BOARD_DATA` names. Open the page in two tabs to see a change of one appear in the other.

The build is the folder `dist`. With a certificate, such as one that `examples/https_server/README.md` makes, the service speaks TLS:

```sh
cd examples/projects_board/dist
BOARD_ADDRESS=127.0.0.1:8443 BOARD_FILES=page BOARD_CERTIFICATE=cert.pem BOARD_KEY=key.pem ./board_service
```

Or as one container image, with a folder outside for the data that the user 65532 may write to:

```sh
asterion build --image examples/projects_board
docker load --input examples/projects_board/dist/board_service.tar
docker run --read-only --cap-drop ALL --publish 8080:8080 --volume /srv/board:/data --env BOARD_DATA=/data/board.json board_service:latest
```

People can also sign in with an account that they have already, at any provider of OpenID Connect. The page then shows a link to it. With a Keycloak that runs on this machine, whose client `board` has `http://localhost:8080/sign-in/back` in its list of addresses:

```sh
BOARD_PROVIDER=http://localhost:9080/realms/shop BOARD_PROVIDER_NAME=Keycloak BOARD_PROVIDER_ID=board \
  BOARD_PROVIDER_SECRET=... BOARD_URL=http://localhost:8080 asterion dev examples/projects_board --port 8080
```

An account from there is a new one, and never one that has a password, whatever name it has.

The board is shared: anybody who signs in can move or delete any project. The file with the data holds the hashes of the sessions of those who are signed in, not their tokens, and only the user of the service can read it. A name can try a password only a few times a minute.
