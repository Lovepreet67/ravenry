#!/usr/bin/env bash
set -euo pipefail

export auth="Bearer eyJ0eXAiOiJKV1QiLCJhbGciOiJSUzI1NiJ9.eyJzdWIiOiJ0MSIsImV4cCI6MTc5NzM2MDI0MSwiaWF0IjoxNzk3MjczODQxLCJtZW1iZXJzaGlwcyI6W3sidGVuYW50X2lkIjoiYzNiYzQ3ZjYtYzAzMC00NjJkLWIxMWItOGNjMTQzYWExZDU1IiwidGVuYW50X25hbWUiOiJ0MSIsInRlbmFudF9zbHVnIjoidDEiLCJyb2xlX2lkIjoiZGQyYWY3ZDUtYWRlNi00OWQ0LWJjNjgtOGQwMjAzYmZhODQ4Iiwicm9sZV90aXRsZSI6IkFkbWluIiwicm9sZV9zbHVnIjoiYWRtaW4ifV0sInVzZXJfaWQiOiIyN2MyODcwMC0yYzFhLTQ2MTAtODA4MC1lNDUwN2I4NjM1Y2YiLCJlbWFpbCI6InQxQGdtYWlsLmNvbSJ9.Cuu-PdKBAjHGLLf-aWLA0yLJO9Iy48OGEMQGiqBRjoUaZU-90c3hGS2Jk7IpHFSEIlMbDpzHknCVKyEW6p4fommMQrwZDiY1X46CwOe-_mbEIhEPQXMR6PhLFeV9cg4cS3BSQQ6STt11tLSW1xeewxwxvViU49w7nybb-xi7zAU-YoJI120Rl3fyC_63IcRAeRAgKaHAwM_yMaG3wbtyi2p6wpeL-LJU87A1BAbhUSoj93qU1X7ASZomIDkJOPlimn80Iqe6UzYyh5MQyPcPbRNAh77OZVfvqlpn43ew_6Fs1LHFpROU4luCl5fycUIZJRdGlsUfunHkUS7lLX_ynA"
export tenant_id="c3bc47f6-c030-462d-b11b-8cc143aa1d55"

autocannon -c 500 -d 1000 -m POST \
  -H "Content-Type: application/json" \
  -H "Authorization: $auth" \
  -b '{"topic_path":"user.created","payload":{"message":"this is the first event","username":"From Ghost"}}' \
  "http://localhost:8080/tenants/${tenant_id}/events"