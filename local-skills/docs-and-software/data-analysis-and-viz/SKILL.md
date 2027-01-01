---
name: data-analysis-and-viz
description: >-
  Runs exploratory data analysis, SQL/DuckDB/Polars/pandas pipelines, statistical tests, and accurate publication-grade visualizations.
  Use when profiling datasets, writing analytical SQL/Python transforms, testing hypotheses, or building charts without statistical distortion.
  Do NOT use when building transactional backend services (backend-service-craft), formatting Office/PDF decks (office-doc-builder), or OCR-ing raw PDFs (document-extract-audit).
license: Apache-2.0
metadata:
  layer: "docs-and-software"
  version: "1.0.0"
  owner: "zeto-core"
---

# Data Analysis and Visualization

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** trust default CSV dtype inference or silently drop `NaN`/null/duplicate rows (because auto-inference strips leading zeros on IDs/ZIPs and silent `.dropna()` biases every downstream aggregate); **instead** inspect schema, null counts, duplicates, and cardinality explicitly and state exact row counts before and after every filter.
2. **Never** leak test/validation data into scalers, imputers, feature encodings, or time-series splits (because fitting transformers before splitting or randomly shuffling temporal data inflates metrics artificially); **instead** split first (chronologically for time series) and fit preprocessing strictly inside training pipelines.
3. **Never** report statistical significance without effect size, sample size (`N`), confidence interval, and assumption/multiple-testing checks (because large `N` yields tiny meaningless p-values and unadjusted repeated tests inflate false positives); **instead** report `N`, effect size, CI, test assumptions, and multiple-comparison corrections.
4. **Never** emit misleading charts such as truncated bar-chart Y-axes, arbitrary dual-axis overlays, 3D pies, or rainbow colormaps without units (because visual distortion misleads stakeholders); **instead** start bar axes at zero, use colorblind-safe palettes (Viridis/Okabe-Ito), label units/timezones/sample sizes, and match chart type to data semantics.
5. **Never** cite summary numbers computed mentally or from truncated previews (because LLMs make arithmetic errors and head-samples miss tail outliers); **instead** compute every metric deterministically via DuckDB, Polars, pandas, or SQL and quote exact script stdout.
6. **Never** join tables without checking join cardinality (1:1 vs. 1:N vs. N:M) before and after merging (because unexpected duplicate keys silently multiply revenue/event totals); **instead** assert expected row counts and key uniqueness before and after every join.

## Routing Boundaries

- **Use when**: Exploratory data analysis (EDA), SQL/DuckDB/Polars/pandas data cleaning and aggregation, statistical hypothesis testing, forecasting diagnostics, and publication-grade chart generation.
- **Do NOT use when**: Transactional backend APIs/migrations (`backend-service-craft`), formatting Word/PowerPoint/Excel deliverables (`office-doc-builder`), or raw PDF OCR/extraction (`document-extract-audit`).

## Workflow

1. **Profile Raw Data**: Inspect file size, row/column counts, explicit dtypes, null rates, duplicates, date ranges, and primary-key uniqueness.
2. **Clean Transparently**: Write deterministic scripts (DuckDB/Polars/pandas) logging exact row counts removed or imputed at each transformation step.
3. **Validate Joins & Splits**: Assert join cardinality and leakage-free train/test or chronological splits before computing KPIs or models.
4. **Compute & Cross-Check**: Run statistical checks/aggregations with an independent sanity check (e.g., total sum reconciliation across breakdowns).
5. **Render & Inspect Visuals**: Export charts at high DPI (`>=150`–`300` DPI) or clean SVG, inspect visually for label clipping/legibility, and cite exact `N`, timeframe, and units.

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] Row-count accounting reported across load, dedup, join, and filter steps (zero silent drops or join blow-ups).
- [ ] Every cited statistic computed by executed code with `N`, units, and uncertainty/effect size where applicable.
- [ ] Every generated chart visually inspected confirming zero clipped labels, zero truncated bar baselines, and colorblind-safe contrast.

## Tool Coverage

- **Free**: DuckDB, Polars, pandas, NumPy, SciPy, statsmodels, scikit-learn, Matplotlib, Seaborn, Altair/Vega-Lite, Plotly, Observable Plot, Jupyter.
- **Commercial**: BigQuery, Snowflake, Databricks, Tableau, Power BI, Hex.
