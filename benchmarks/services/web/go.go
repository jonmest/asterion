package main

import (
	"cmp"
	"context"
	"encoding/json"
	"html/template"
	"log"
	"math/rand/v2"
	"net/http"
	"os"
	"slices"
	"strconv"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgxpool"
)

type greeting struct {
	Message string `json:"message"`
}

type world struct {
	ID     int64 `json:"id"`
	Number int64 `json:"number"`
}

type fortune struct {
	ID      int64
	Message string
}

var page = template.Must(template.New("page").Parse(
	`<!DOCTYPE html><html><head><title>Fortunes</title></head><body><table><tr><th>id</th><th>message</th></tr>` +
		`{{range .}}<tr><td>{{.ID}}</td><td>{{.Message}}</td></tr>{{end}}</table></body></html>`))

type service struct{ pool *pgxpool.Pool }

func (s service) randomWorld(ctx context.Context) (world, error) {
	var w world
	row := s.pool.QueryRow(ctx, "select id, number from worlds where id = $1", rand.Int64N(10000)+1)
	err := row.Scan(&w.ID, &w.Number)
	return w, err
}

// How many rows a request asks for, from 1 to 100.
func count(r *http.Request) int {
	count, _ := strconv.Atoi(r.URL.Query().Get("count"))
	return min(max(count, 1), 100)
}

func (s service) one(r *http.Request) (any, error) { return s.randomWorld(r.Context()) }

func (s service) many(r *http.Request) (any, error) {
	worlds := make([]world, count(r))
	for i := range worlds {
		w, err := s.randomWorld(r.Context())
		if err != nil {
			return nil, err
		}
		worlds[i] = w
	}
	return worlds, nil
}

func (s service) changed(r *http.Request) (any, error) {
	worlds := make([]world, count(r))
	for i := range worlds {
		w, err := s.randomWorld(r.Context())
		if err != nil {
			return nil, err
		}
		w.Number = rand.Int64N(10000) + 1
		if _, err := s.pool.Exec(r.Context(), "update worlds set number = $1 where id = $2", w.Number, w.ID); err != nil {
			return nil, err
		}
		worlds[i] = w
	}
	return worlds, nil
}

func (s service) page(w http.ResponseWriter, r *http.Request) {
	rows, err := s.pool.Query(r.Context(), "select id, message from fortunes")
	if err != nil {
		failed(w, err)
		return
	}
	fortunes, err := pgx.CollectRows(rows, pgx.RowToStructByPos[fortune])
	if err != nil {
		failed(w, err)
		return
	}
	fortunes = append(fortunes, fortune{0, "Added while the page was asked for"})
	slices.SortFunc(fortunes, func(one, other fortune) int { return cmp.Compare(one.Message, other.Message) })
	w.Header().Set("Content-Type", "text/html; charset=utf-8")
	if err := page.Execute(w, fortunes); err != nil {
		log.Print(err)
	}
}

func failed(w http.ResponseWriter, err error) {
	log.Print(err)
	http.Error(w, "something went wrong", http.StatusInternalServerError)
}

func asJSON(answer func(*http.Request) (any, error)) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		value, err := answer(r)
		if err != nil {
			failed(w, err)
			return
		}
		w.Header().Set("Content-Type", "application/json")
		if err := json.NewEncoder(w).Encode(value); err != nil {
			log.Print(err)
		}
	}
}

func main() {
	config, err := pgxpool.ParseConfig(os.Getenv("DATABASE_URL"))
	if err != nil {
		log.Fatal(err)
	}
	config.MaxConns = 16
	pool, err := pgxpool.NewWithConfig(context.Background(), config)
	if err != nil {
		log.Fatal(err)
	}
	s := service{pool}
	http.HandleFunc("GET /text", func(w http.ResponseWriter, _ *http.Request) { w.Write([]byte("Hello, World!")) })
	http.HandleFunc("GET /json", asJSON(func(*http.Request) (any, error) { return greeting{"Hello, World!"}, nil }))
	http.HandleFunc("GET /one", asJSON(s.one))
	http.HandleFunc("GET /many", asJSON(s.many))
	http.HandleFunc("GET /page", s.page)
	http.HandleFunc("GET /changed", asJSON(s.changed))
	log.Fatal(http.ListenAndServe("127.0.0.1:"+os.Args[1], nil))
}
