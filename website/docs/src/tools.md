# Auditing & CI/CD Tools

Tools built on Plasmate for site auditing, accessibility testing, and CI/CD integration.

## Site Auditor

Check a public page for SEO and content issues before crawling the rest of
your site. [Install the native engine](install) first. The auditor runs the
`plasmate` executable directly, so you can skip the Python SDK.

On macOS or Linux, start in an empty directory with Git and Python 3.10 or
later. Install the auditor from source at the tested revision.

```bash
plasmate --version
python3 -m venv .venv
. .venv/bin/activate
git clone https://github.com/plasmate-labs/plasmate-audit.git
git -C plasmate-audit checkout --detach 181c51935cbf90152cae92ae7b6f1fa711a2f7f8
python -m pip install ./plasmate-audit
```

Replace the example URL with a public page you control.

```bash
plasmate-audit https://example.com/ --max-pages 1 --json
```

Look for your URL and page title in the `pages` array. If it's empty,
check that the engine is on your PATH and the URL is publicly reachable.
A failed fetch can still count toward `pages_crawled` and produce a score of
100. Once you see your page, increase `--max-pages` to follow internal links.

**Python API:**

```python
from plasmate_audit import audit_site

result = audit_site("https://example.com", max_pages=1)
if not result["pages"]:
    raise RuntimeError("No pages fetched")
print(f"Score: {result['score']}/100")
print(f"Errors: {result['errors']}, Warnings: {result['warnings']}")
```

**Checks:** missing titles, heading structure, empty links, thin content, images without alt text.

[GitHub](https://github.com/plasmate-labs/plasmate-audit)

---

## Accessibility Auditor

Analyze what a screen reader would "see" using Plasmate's Semantic Object Model.

```bash
pip install plasmate plasmate-a11y

python -m plasmate_a11y https://example.com
```

**Python API:**

```python
from plasmate_a11y import audit_url

result = audit_url("https://example.com")
for issue in result['issues']:
    print(f"[{issue['severity']}] {issue['message']}")
```

**Checks:** heading hierarchy, image alt text, link text quality, form labels, page language, landmark regions.

[GitHub](https://github.com/plasmate-labs/plasmate-a11y)

---

## GitHub Action

Save this workflow as `.github/workflows/page-check.yml` on your default
branch. In **Actions**, select **Check page title** and choose **Run workflow**.
The first run checks that Plasmate can read the title of a public page.

```yaml
name: Check page title
on: workflow_dispatch
permissions: {}
jobs:
  check:
    runs-on: ubuntu-latest
    steps:
      - id: som
        uses: plasmate-labs/som-action@d28bfdcc2ff8bbb5935a760961ea85c2ac749717 # v1.0.0
        with:
          url: https://example.com/
      - name: Verify page title
        env:
          PAGE_TITLE: ${{ steps.som.outputs.title }}
          EXPECTED_TITLE: Example Domain
        run: |
          printf 'Page title: %s\n' "$PAGE_TITLE"
          test "$PAGE_TITLE" = "$EXPECTED_TITLE"
```

Look for `Page title: Example Domain` in the verification step. To check a
deployment, change both `url` and `EXPECTED_TITLE`. An empty or unexpected
title fails the step. Use `steps.som.outputs.som` for the full SOM JSON.
The `tokens` output estimates size in bytes divided by four.

[GitHub](https://github.com/plasmate-labs/som-action)

---

## Jupyter Notebooks

[Install the native engine](install) before starting Jupyter. The first
notebook runs the `plasmate` command in a subprocess. The Python package
alone leaves that command missing.

On macOS or Linux, use the same terminal where `plasmate --version` works.
You'll need Git and Python 3.12 for this example.

```bash
git clone https://github.com/plasmate-labs/notebooks.git
cd notebooks
python3.12 -m venv .venv
. .venv/bin/activate
python -m pip install -r requirements.txt
python -m notebook 01-getting-started.ipynb
```

Skip the `!pip install plasmate -q` cell because the requirements already
include the package. Run `!plasmate --version`, then try this in a new cell
to check that the kernel can compile a page offline.

```python
import json
import subprocess

page = subprocess.check_output(
    ["plasmate", "compile"], input="<title>First notebook</title>", text=True
)
print(json.loads(page)["title"])
```

Once you see `First notebook`, continue to **Your First SOM Fetch**.
If the command is missing, restart Jupyter from the terminal where the
engine is on your PATH.

**Notebooks:**
1. Getting Started - explore SOM structure
2. Token Comparison - measure HTML vs SOM across 10 sites
3. Batch Extraction - process 20+ URLs in parallel
4. Research Agent - build a web research pipeline

[GitHub](https://github.com/plasmate-labs/notebooks)

---

## Replit Template

The [Replit template](https://replit.com/github/plasmate-labs/replit-template)
runs `plasmate fetch` from Python. Its Python requirements alone leave the
native command missing. If Run reports `FileNotFoundError` for `plasmate`,
[install the native engine](install) in the environment running the demo.

To run the demo locally on macOS or Linux, start in an empty directory
with Git and Python 3.12. Use the terminal where `plasmate --version` works.

```bash
git clone https://github.com/plasmate-labs/replit-template.git
cd replit-template
git checkout --detach e1561d14cc84158b7dbc4900d5398f811861076d
python3.12 -m venv .venv
. .venv/bin/activate
python -m pip install -r requirements.txt
python -c 'import subprocess; subprocess.run(["plasmate", "--version"], check=True)'
```

Once Python prints the engine version, set `URL` near the top of `main.py`
to a public page you control. Run `python main.py` and check the title and
content regions against your page. The demo requests the URL twice, once
with Plasmate and once with Python for the HTML comparison.
