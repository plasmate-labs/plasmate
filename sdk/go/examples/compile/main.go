// Command compile reads HTML from stdin and prints the document title and link count.
package main

import (
	"flag"
	"fmt"
	"io"
	"log"
	"os"

	plasmate "github.com/plasmate-labs/plasmate/sdk/go"
)

func main() {
	pageURL := flag.String("url", "https://localhost/", "document URL for stable IDs (never fetched)")
	flag.Parse()

	html, err := io.ReadAll(os.Stdin)
	if err != nil {
		log.Fatal(err)
	}
	som, err := plasmate.NewClient().CompileHTML(string(html), *pageURL)
	if err != nil {
		log.Fatal(err)
	}
	fmt.Printf("Title: %s\nLinks: %d\n", som.Title, len(plasmate.FindByTag(som, "link")))
}
