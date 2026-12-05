#!/bin/sh
# Validation against closed-form results. Usage: tests/validate.sh [path/to/solidsim]
B=${1:-target/release/solidsim}
$B run '{"model":"box:100,10,10","resolution":100,"fix":["xmin"],"loads":[{"region":"xmax","force":[0,0,-100]}]}' | grep -E 'max_displacement_mm|away_from_supports_MPa'
echo "  expect ~0.2016 mm, ~60 MPa"
$B run '{"model":"box:100,10,10","resolution":50,"analysis":"modal","fix":["xmin"],"modes":2}' | tr -d '\n ' | grep -o '"frequencies_Hz":\[[^]]*\]'
echo "  expect ~810 Hz"
$B run '{"model":"box:100,10,10","resolution":100,"analysis":"thermal","temps":[{"region":"xmin","t":20}],"heat":[{"region":"xmax","watts":5}]}' | grep max_temp_C
echo "  expect 120 C"
