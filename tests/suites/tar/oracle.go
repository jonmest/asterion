// Writes what the tar package of Go reads in the files that it is given, as JSON: the source of
// list.json. A file that it refuses is null.
package main

import (
	"archive/tar"
	"encoding/json"
	"fmt"
	"io"
	"os"
	"path"
	"path/filepath"
	"strings"
	"unicode/utf8"
)

type entry struct {
	Name        string `json:"name"`
	Kind        string `json:"kind"`
	Permissions int64  `json:"permissions"`
	Changed     int64  `json:"changed"`
	Size        int64  `json:"size"`
	Text        string `json:"text"`
}

// Our names have no `./` before them and no `/` at the end.
func clean(name string) string {
	if strings.HasPrefix(name, "/") {
		return path.Clean(name)
	}
	parts := []string{}
	for _, part := range strings.Split(name, "/") {
		if part != "" && part != "." {
			parts = append(parts, part)
		}
	}
	if len(parts) == 0 {
		return "."
	}
	return strings.Join(parts, "/")
}

func read(file string) any {
	source, err := os.Open(file)
	if err != nil {
		panic(err)
	}
	entries := []entry{}
	reader := tar.NewReader(source)
	for {
		header, err := reader.Next()
		if err == io.EOF {
			return entries
		}
		if err != nil {
			fmt.Fprintln(os.Stderr, file, err)
			return nil
		}
		for key := range header.PAXRecords {
			if strings.HasPrefix(key, "GNU.sparse") {
				return "holes"
			}
		}
		kind := "Special"
		switch header.Typeflag {
		case tar.TypeXGlobalHeader:
			continue
		case tar.TypeReg, tar.TypeRegA, tar.TypeCont:
			kind = "PlainFile"
		case tar.TypeDir:
			kind = "Folder"
		case tar.TypeSymlink:
			kind = "Link " + header.Linkname
		case tar.TypeLink:
			kind = "HardLink " + clean(header.Linkname)
		case tar.TypeGNUSparse:
			return "holes"
		}
		content, err := io.ReadAll(io.LimitReader(reader, 100000))
		if err != nil {
			fmt.Fprintln(os.Stderr, file, err)
			return nil
		}
		text := string(content)
		if !utf8.ValidString(text) || len(text) > 1000 {
			text = fmt.Sprintf("%d bytes", len(text))
		}
		size := header.Size
		if kind != "PlainFile" {
			size = 0
		}
		entries = append(entries, entry{clean(header.Name), kind, header.Mode & 0777,
			header.ModTime.UnixMilli(), size, text})
	}
}

func main() {
	all := map[string]any{}
	for _, file := range os.Args[1:] {
		all[filepath.Base(filepath.Dir(file))+"/"+filepath.Base(file)] = read(file)
	}
	encoder := json.NewEncoder(os.Stdout)
	encoder.SetIndent("", " ")
	encoder.SetEscapeHTML(false)
	encoder.Encode(all)
}
