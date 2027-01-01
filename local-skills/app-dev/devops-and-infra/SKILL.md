---
name: devops-and-infra
description: >-
  Authors and hardens Docker/Compose configs, Terraform/OpenTofu IaC, Kubernetes manifests, CI/CD pipelines, and cloud IAM/cost controls.
  Use when writing Dockerfiles, IaC modules, K8s deployments, multi-stage CI/CD workflows, or auditing cloud permissions and spend.
  Do NOT use when running routine gh CLI PR/Actions triage (gh-pr-ci-triage), writing application business logic (backend-service-craft), or auditing app code vulnerabilities (app-security-hardening).
license: Apache-2.0
metadata:
  layer: "app-dev"
  version: "1.0.0"
  owner: "zeto-core"
---

# DevOps, Containers, and Infrastructure as Code

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** use unpinned `:latest` container base images or run application containers as `root` (because mutable tags break reproducible builds and root containers widen escape blast radius); **instead** pin exact version/digest tags, use multi-stage minimal images, and set a non-root `USER` with read-only root filesystem where feasible.
2. **Never** run `terraform apply`, `tofu apply`, or destructive `kubectl apply/delete` without inspecting a saved plan/diff first (because unintended resource replacements cause live data loss and downtime); **instead** run `plan` / `--dry-run=server`, review destroy/replace actions, and require explicit user approval before mutating live infrastructure.
3. **Never** bake credentials, cloud keys, or private build secrets into Docker layers, CI YAML literals, or Terraform state outputs (because image layers and state files retain plaintext secrets permanently); **instead** use Docker BuildKit secret mounts (`--mount=type=secret`), OIDC workload identity, and secret managers with `sensitive = true`.
4. **Never** grant wildcard IAM permissions (`Action: "*"` / `Resource: "*"`) or Kubernetes `cluster-admin` to workloads (because over-privileged service accounts turn minor bugs into full account takeover); **instead** scope least-privilege actions to explicit ARNs/namespaces.
5. **Never** deploy Kubernetes workloads or cloud autoscalers without explicit CPU/memory requests/limits, liveness/readiness probes, and budget/scale caps (because unbounded workloads trigger OOM cascade or runaway cloud spend); **instead** define resource bounds, probes, `maxReplicas`, and billing alarms.
6. **Never** author CI/CD workflows with unpinned third-party action tags (`@main` or mutable `@v4`) on privileged triggers (because supply-chain tag hijacks exfiltrate CI secrets); **instead** pin actions by full commit SHA and set minimal top-level `permissions:`.

## Routing Boundaries

- **Use when**: Dockerfiles/Compose hardening, Terraform/OpenTofu IaC, Kubernetes/Helm manifests, multi-stage CI/CD pipeline authoring, cloud IAM least-privilege, and cost/autoscaling guardrails.
- **Do NOT use when**: Remote GitHub PR/CI log triage via `gh` (`gh-pr-ci-triage`), backend service endpoints (`backend-service-craft`), or app-level OWASP/secret rotation (`app-security-hardening`).

## Workflow

1. **Probe Environment & Versions**: Verify installed CLI versions (`docker`, `terraform`/`tofu`, `kubectl`, `helm`, `hadolint`) and target cloud/cluster context before acting.
2. **Design Least-Privilege Config**: Author minimal multi-stage containers, pinned dependencies, explicit IAM scopes, resource bounds, and health probes.
3. **Lint & Validate Statically**: Run `hadolint`, `terraform fmt -check && terraform validate`, `tflint`, `actionlint`, `kubeconform`, or `trivy config`.
4. **Dry-Run & Inspect Diff**: Generate `terraform plan` or `kubectl diff` and inspect every create/modify/destroy operation explicitly.
5. **Require Approval for Live Applies**: Present exact plan summary, rollback path, and cost impact before any live apply.

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] Static validators pass (`hadolint`, `terraform validate`, `actionlint`, `kubeconform`, or `trivy config`).
- [ ] Container builds cleanly, runs as non-root (`id` != 0), and contains zero baked secrets (`docker history`).
- [ ] Live IaC/cluster changes reviewed via saved `plan`/`diff` with explicit user approval before apply.

## Tool Coverage

- **Free**: Docker / Podman, BuildKit, OpenTofu / Terraform OSS, Kubernetes / Helm, `hadolint`, `tflint`, `actionlint`, `kubeconform`, `trivy`.
- **Commercial**: Terraform Cloud, Pulumi Cloud, AWS/GCP/Azure managed IAM & billing budgets, Datadog Infrastructure.
