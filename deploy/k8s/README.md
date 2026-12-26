# Kubernetes Production Deployment Pack

Manifests for deploying `rust-axum-marketplace` (`marketplace-api` + `marketplace-web`) to Kubernetes with Prometheus scraping, non-root hardened pods, WebSocket/SSE Ingress timeouts, and HorizontalPodAutoscaler (HPA).

## Quick Apply

```bash
kubectl apply -f deploy/k8s/namespace.yaml
# Copy and fill real secrets (or wire ExternalSecrets / SealedSecrets)
cp deploy/k8s/configmap-secret.example.yaml deploy/k8s/configmap-secret.yaml
kubectl apply -f deploy/k8s/configmap-secret.yaml
kubectl apply -f deploy/k8s/api-deployment.yaml
kubectl apply -f deploy/k8s/web-deployment.yaml
kubectl apply -f deploy/k8s/ingress-hpa.yaml
```
