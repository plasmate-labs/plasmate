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

Fetch web pages with Plasmate in your CI/CD workflows.

```yaml
- uses: plasmate-labs/som-action@v1
  with:
    url: https://example.com
  id: som

- run: echo "Page title: ${{ steps.som.outputs.title }}"
```

**Outputs:** `som` (full SOM JSON), `title` (page title), `tokens` (token count).

Use cases:
- Verify deployed content after deploy
- Monitor page structure changes
- Content regression testing
- Automated accessibility checks in CI

[GitHub](https://github.com/plasmate-labs/som-action)

---

## Jupyter Notebooks

Interactive notebooks for learning Plasmate. Run locally or on Google Colab.

```bash
pip install plasmate jupyter tiktoken pandas matplotlib
git clone https://github.com/plasmate-labs/notebooks
cd notebooks
jupyter notebook
```

**Notebooks:**
1. Getting Started - explore SOM structure
2. Token Comparison - measure HTML vs SOM across 10 sites
3. Batch Extraction - process 20+ URLs in parallel
4. Research Agent - build a web research pipeline

[![Open In Colab](https://colab.research.google.com/assets/colab-badge.svg)](https://colab.research.google.com/github/plasmate-labs/notebooks/blob/main/01-getting-started.ipynb)

[GitHub](https://github.com/plasmate-labs/notebooks)

---

## Replit Template

Try Plasmate in your browser with zero setup.

[![Run on Replit](https://replit.com/badge/github/plasmate-labs/replit-template)](https://replit.com/github/plasmate-labs/replit-template)

[GitHub](https://github.com/plasmate-labs/replit-template)
