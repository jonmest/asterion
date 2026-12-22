# notes_database

A web service that keeps notes in one file with SQLite, and finds them by the start of their words. It needs no server: the program is one file, and it makes `notes.db` next to it.

    asterion build --target native examples/notes_database
    examples/notes_database/dist/notes_database notes.db

Then keep a note, look for it, and remove it:

    curl -s -H 'content-type: application/json' http://127.0.0.1:8087/notes -d '{"title":"Tea","text":"Two spoons of green leaves","tags":["kitchen"]}'
    curl -s 'http://127.0.0.1:8087/notes?search=gree'
    curl -s -X DELETE http://127.0.0.1:8087/notes/1

`src/notes.ast` has the tables and the SQL, and `src/main.ast` the web service. The tests run the same SQL on a database in memory: `asterion test examples/notes_database`.
