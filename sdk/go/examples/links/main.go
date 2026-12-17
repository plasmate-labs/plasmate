// Command links reads one SOM document from stdin and prints its link destinations.
package main

import (
	"fmt"
	"io"
	"log"
	"os"

	plasmate "github.com/plasmate-labs/plasmate/sdk/go"
)

func main() {
	data, err := io.ReadAll(os.Stdin)
	if err != nil {
		log.Fatal(err)
	}
	som, err := plasmate.Parse(data)
	if err != nil {
		log.Fatal(err)
	}
	for _, link := range plasmate.FindByTag(som, "link") {
		if link.Attrs != nil && link.Attrs.Href != nil {
			fmt.Println(*link.Attrs.Href)
		}
	}
}
