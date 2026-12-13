// CHECKS: port-hazard-long-double
double total;
typedef double extended;
struct sample {
  double values[4];
};
double scale(double x) { return x * 2.0; }
float narrow(double x) { return (float)x * 1.5f; }
// A chain of function-pointer typedefs sharing each level twice: the
// long-double search must visit each distinct function type once, not
// exponentially many times, and must not report any of these levels.
typedef double (*chain0)(double, double);
typedef double (*chain1)(chain0, chain0);
typedef double (*chain2)(chain1, chain1);
typedef double (*chain3)(chain2, chain2);
typedef double (*chain4)(chain3, chain3);
typedef double (*chain5)(chain4, chain4);
typedef double (*chain6)(chain5, chain5);
