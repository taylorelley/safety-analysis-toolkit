// CHECKS: port-hazard-long-double
double total;
typedef double extended;
struct sample {
  double values[4];
};
double scale(double x) { return x * 2.0; }
float narrow(double x) { return (float)x * 1.5f; }
