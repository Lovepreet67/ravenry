#!/usr/bin/env bash
set -euo pipefail

export auth="Bearer eyJ0eXAiOiJKV1QiLCJhbGciOiJSUzI1NiJ9.eyJzdWIiOiJ0MSIsImV4cCI6MTc5NTk3NzY5OCwiaWF0IjoxNzk1ODkxMjk4LCJtZW1iZXJzaGlwcyI6W3sidGVuYW50X2lkIjoiNTc0YjAxZTMtMzI0ZC00MDczLTgyNGItMWEwYzIzMDk3MmNlIiwidGVuYW50X25hbWUiOiJ0MSIsInRlbmFudF9zbHVnIjoidDEiLCJyb2xlX2lkIjoiZTA0ODhmYmUtMjgyNC00YmU2LTg5YjktMTJhNTZhMGFhNDM3Iiwicm9sZV90aXRsZSI6IkFkbWluIiwicm9sZV9zbHVnIjoiYWRtaW4ifV0sInVzZXJfaWQiOiI4YTE5MDA5ZC1iN2UwLTQzMDMtOTBhNy1mNDUxNWMwZTBkMzgiLCJlbWFpbCI6InQxQGdtYWlsLmNvbSJ9.EM9LpRC8elV1FZDusuvF4nfZnMx50NL7y_XdL0MR7GmxpP7OArctb80HYfxjcECZM6gOF06n2X20HNPdwJbLMWNZ2-GB-w_DR51q49oFRvE4PVieBXckfPK97EWGWNxZtZ1PDIGR7vuoFJ31tC8z1-Q47nJsISQcbo3KYksQ0mHMpXtQN4AqQURnnlyKDt3UkEwuR_4tHx6cLBV1IjWTORI8G2-jYDgws7j6YIorMiNN4_SGaz-dKu1loaYftCQJVufmCuvR14LDDFEeBMBahSlrWoAp5YSsbpchEu2i2Dn_QBvmsHeP0ndMS4nUoaQbxXLfxiEB9zumDo6h-HVfFw"
export tenant_id="574b01e3-324d-4073-824b-1a0c230972ce"

autocannon -c 100 -d 60 -m POST \
  -H "Content-Type: application/json" \
  -H "Authorization: $auth" \
  -b '{"topic_path":"user.created","payload":{"message":"this is the first event","username":"From Ghost"}}' \
  "http://localhost:8080/tenants/${tenant_id}/events"