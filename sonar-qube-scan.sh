cd "$(dirname "$0")"

SONAR_SCANNER="$SONAR_SCANNER_ROOT/bin/sonar-scanner"

$SONAR_SCANNER \
  -Dsonar.projectKey=chromatic-tuner \
  -Dsonar.sources=. \
  -Dsonar.exclusions="target/**,**/*.test.rs" \
  -Dsonar.host.url=http://localhost:9000 \
  -Dsonar.token=sqp_d5e9781d6d0725c918a029a9331b151aad4b6bec \
  -Dsonar.rust.lcov.reportPaths=target/debug/lcov.info


  