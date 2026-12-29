// ask.go <url>: the same as `ask.mjs` with `net/http`.
package main

import (
	"bufio"
	"bytes"
	"fmt"
	"io"
	"net/http"
	"os"
	"strings"
	"time"
)

func main() {
	client := &http.Client{Timeout: 20 * time.Second}
	ask := func(path, method string, size int) string {
		var body io.Reader
		if method == "POST" {
			body = bytes.NewReader(bytes.Repeat([]byte("A"), size))
		}
		request, err := http.NewRequest(method, os.Args[1]+path, body)
		if err != nil {
			return err.Error()
		}
		answer, err := client.Do(request)
		if err != nil {
			return "broken off"
		}
		defer answer.Body.Close()
		all, err := io.ReadAll(answer.Body)
		if err != nil {
			return "broken off"
		}
		return fmt.Sprintf("%d %d", answer.StatusCode, len(all))
	}
	lines := bufio.NewScanner(os.Stdin)
	for lines.Scan() {
		parts := strings.Split(lines.Text(), " ")
		var size int
		fmt.Sscan(parts[2], &size)
		first := ask(parts[0], parts[1], size)
		fmt.Printf("%s: %s, then %s\n", lines.Text(), first, ask("/hello", "GET", 0))
	}
}
