// CHECKS: port-hazard-long-double
long double total; // NONCOMPLIANT
typedef long double extended; // NONCOMPLIANT
struct sample {
  long double values[4]; // NONCOMPLIANT
};
long double scale(double x) { // NONCOMPLIANT
  return (long double)x * 2; // NONCOMPLIANT
}
double rounded(double x) { return (double)(x * 1.5L); } // NONCOMPLIANT
typedef long double (*fn)(void); // NONCOMPLIANT
long double (*fp)(void); // NONCOMPLIANT
typedef double (*fn_param)(long double); // NONCOMPLIANT
