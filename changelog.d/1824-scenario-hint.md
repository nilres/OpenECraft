- **Notes on motor circuits the check does not test:** the project check notes a motor behind a contactor
  when the project has no simulation scenario, and a motor whose phases arrive in the order of
  anticlockwise rotation without a contactor that exchanges them. New projects from the motor starter
  templates bring scenarios for start and stop, which find a missing self-holding contact and swapped
  phases (#1824).
