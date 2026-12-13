// SPDX-License-Identifier: Apache-2.0
// Original port-hazard checks for moving C/C++ code from AIX on POWER
// (big-endian ppc64, XL C/C++) to Linux on x86_64 or AArch64 (little-endian,
// GCC/Clang). They report code whose meaning can change between the two
// platforms so it can be reviewed before differential testing. They are not
// MISRA checks and claim no guideline. See docs/port-hazards.md for what each
// check cannot find.
#include "PortHazard.h"
#include "clang-tidy/ClangTidyCheck.h"
#include "clang/AST/ASTContext.h"
#include "clang/AST/Attr.h"
#include "clang/AST/ParentMapContext.h"
#include "clang/ASTMatchers/ASTMatchFinder.h"
#include "clang/Lex/PPCallbacks.h"
#include "clang/Lex/Preprocessor.h"
#include "llvm/ADT/APSInt.h"
#include "llvm/ADT/StringSet.h"
#include <functional>
#include <map>
#include <set>
#include <string>

namespace safety::port {
namespace {
using namespace clang;
using namespace clang::ast_matchers;
using clang::tidy::ClangTidyCheck;
using clang::tidy::ClangTidyContext;
using llvm::APInt;
using llvm::APSInt;

// Shared base: C and C++, at most one diagnostic per location.
class Hazard : public ClangTidyCheck {
public:
  using ClangTidyCheck::ClangTidyCheck;
  bool isLanguageVersionSupported(const LangOptions &) const override { return true; }

protected:
  void report(SourceLocation Loc, llvm::StringRef Message) {
    if (Loc.isInvalid() || !Seen.insert(Loc.getRawEncoding()).second) return;
    diag(Loc, Message);
  }
  std::set<unsigned> Seen;
};

// Strip arrays to the element type.
QualType element(const ASTContext &C, QualType T) {
  while (const auto *A = C.getAsArrayType(T)) T = A->getElementType();
  return T;
}
bool plainChar(QualType T) {
  const auto *B = T.getCanonicalType()->getAs<BuiltinType>();
  return B && (B->getKind() == BuiltinType::Char_S || B->getKind() == BuiltinType::Char_U);
}
// Size in bits of a scalar (or array element) whose byte order matters, or 0.
uint64_t scalarBits(const ASTContext &C, QualType T) {
  T = element(C, T).getCanonicalType();
  if (T->isIncompleteType() || T->isDependentType()) return 0;
  if (!(T->isIntegerType() || T->isRealFloatingType() || T->isAnyPointerType() || T->isEnumeralType()))
    return 0;
  return C.getTypeSize(T);
}
bool constantIn(const Expr *E, const ASTContext &C, int64_t Low, int64_t High) {
  Expr::EvalResult R;
  if (!E || E->isValueDependent() || !E->EvaluateAsInt(R, C)) return false;
  // Compare as APSInt: getSExtValue() aborts for values wider than int64_t
  // (for example a __int128 constant), which must simply be out of range.
  const APSInt &V = R.Val.getInt();
  return V >= Low && V <= High;
}
// Whether an integer constant keeps its value when converted to Dest.
bool fitsInType(const APSInt &V, QualType Dest, const ASTContext &C) {
  QualType D = Dest.getCanonicalType();
  unsigned Bits = static_cast<unsigned>(C.getTypeSize(D));
  if (!Bits) return false;
  bool Unsigned = D->isUnsignedIntegerOrEnumerationType();
  APSInt Low = Unsigned ? APSInt(APInt::getMinValue(Bits), true)
                        : APSInt(APInt::getSignedMinValue(Bits), false);
  APSInt High = Unsigned ? APSInt(APInt::getMaxValue(Bits), true)
                         : APSInt(APInt::getSignedMaxValue(Bits), false);
  return APSInt::compareValues(V, Low) >= 0 && APSInt::compareValues(V, High) <= 0;
}
// Storage class of a scalar: byte reinterpretation across classes (for
// example uint32_t read as float) yields a different value, and the byte
// representation itself differs between big-endian AIX and little-endian
// Linux, unlike a same-class cast (uint32_t to int32_t), which is benign.
enum class ScalarClass { Integer, Floating, Pointer, Other };
ScalarClass scalarClass(const ASTContext &C, QualType T) {
  T = element(C, T).getCanonicalType();
  if (T->isAnyPointerType()) return ScalarClass::Pointer;
  if (T->isRealFloatingType()) return ScalarClass::Floating;
  if (T->isIntegerType()) return ScalarClass::Integer; // includes bool and enums
  return ScalarClass::Other;
}
const BinaryOperator *parentOperator(ASTContext &C, const Expr &E) {
  for (const auto &P : C.getParents(E)) {
    if (const auto *B = P.get<BinaryOperator>()) return B;
    if (const auto *X = P.get<Expr>())
      if (isa<ParenExpr, ImplicitCastExpr>(X)) return parentOperator(C, *X);
  }
  return nullptr;
}
bool inSwitchCondition(ASTContext &C, const Expr &E) {
  for (const auto &P : C.getParents(E)) {
    if (const auto *S = P.get<SwitchStmt>()) return S->getCond() && S->getCond()->IgnoreParenImpCasts() == E.IgnoreParenImpCasts();
    if (const auto *X = P.get<Expr>())
      if (isa<ParenExpr, ImplicitCastExpr>(X)) return inSwitchCondition(C, *X);
  }
  return false;
}

// Byte-order dependence: unions overlaying members of different element
// sizes or scalar classes, and pointer casts that view a scalar through a
// scalar of another size or class.
class TypePunning final : public Hazard {
public:
  using Hazard::Hazard;
  void registerMatchers(MatchFinder *F) override {
    F->addMatcher(recordDecl(isUnion(), isDefinition(), unless(isImplicit())).bind("union"), this);
    F->addMatcher(explicitCastExpr(hasCastKind(CK_BitCast), unless(isInTemplateInstantiation())).bind("cast"), this);
  }
  void check(const MatchFinder::MatchResult &R) override {
    const ASTContext &C = *R.Context;
    if (const auto *U = R.Nodes.getNodeAs<RecordDecl>("union")) {
      std::set<uint64_t> Sizes;
      std::set<ScalarClass> Classes;
      uint64_t Widest = 0;
      for (const auto *Field : U->fields()) {
        if (uint64_t Bits = scalarBits(C, Field->getType())) {
          Sizes.insert(Bits);
          Classes.insert(scalarClass(C, Field->getType()));
          if (Bits > Widest) Widest = Bits;
        }
      }
      if (Widest > 8 && Sizes.size() > 1)
        report(U->getLocation(), "union overlays members of different sizes; the value read depends on byte order, which differs between big-endian AIX and little-endian Linux");
      else if (Widest > 8 && Classes.size() > 1)
        report(U->getLocation(), "union overlays members of different scalar classes; its byte representation differs between big-endian AIX and little-endian Linux");
      return;
    }
    const auto *Cast = R.Nodes.getNodeAs<ExplicitCastExpr>("cast");
    QualType From = Cast->getSubExpr()->getType(), To = Cast->getType();
    if (!From->isPointerType() || !To->isPointerType()) return;
    QualType FromPointee = From->getPointeeType(), ToPointee = To->getPointeeType();
    if (FromPointee->isVoidType() || ToPointee->isVoidType()) return;
    uint64_t FromBits = scalarBits(C, FromPointee), ToBits = scalarBits(C, ToPointee);
    if (!FromBits || !ToBits) return;
    if (FromBits != ToBits)
      report(Cast->getBeginLoc(), "pointer cast reinterprets storage as a scalar of another size; the result depends on byte order");
    else if (scalarClass(C, FromPointee) != scalarClass(C, ToPointee))
      report(Cast->getBeginLoc(), "pointer cast reinterprets storage as a scalar of another class; its byte representation differs between big-endian AIX and little-endian Linux");
  }
};

// Records or multibyte scalars passed whole to file or socket I/O: their
// on-disk or wire layout follows the host byte order, padding and data model.
class RawRecordIo final : public Hazard {
public:
  using Hazard::Hazard;
  void registerMatchers(MatchFinder *F) override {
    F->addMatcher(callExpr(callee(functionDecl(hasAnyName("::fwrite", "::fread"))), argumentCountAtLeast(1)).bind("first"), this);
    F->addMatcher(callExpr(callee(functionDecl(hasAnyName("::write", "::read", "::pwrite", "::pread", "::send", "::recv", "::sendto", "::recvfrom"))),
                           argumentCountAtLeast(2)).bind("second"), this);
  }
  void check(const MatchFinder::MatchResult &R) override {
    const CallExpr *Call = R.Nodes.getNodeAs<CallExpr>("first");
    unsigned Index = 0;
    if (!Call) {
      Call = R.Nodes.getNodeAs<CallExpr>("second");
      Index = 1;
    }
    const Expr *Buffer = Call->getArg(Index)->IgnoreParenCasts();
    QualType T = Buffer->getType();
    if (!T->isPointerType() && !T->isArrayType()) return;
    QualType Pointee = T->isPointerType() ? T->getPointeeType() : R.Context->getAsArrayType(T)->getElementType();
    Pointee = element(*R.Context, Pointee).getCanonicalType();
    if (Pointee->isRecordType())
      report(Buffer->getBeginLoc(), "record transferred as raw bytes; its layout, padding and byte order differ between AIX and Linux");
    else if (scalarBits(*R.Context, Pointee) > 8)
      report(Buffer->getBeginLoc(), "multibyte scalar transferred as raw bytes; its byte order differs between big-endian AIX and little-endian Linux");
  }
};

class BitField final : public Hazard {
public:
  using Hazard::Hazard;
  void registerMatchers(MatchFinder *F) override {
    F->addMatcher(fieldDecl(isBitField(), unless(isImplicit())).bind("field"), this);
  }
  void check(const MatchFinder::MatchResult &R) override {
    const auto *Field = R.Nodes.getNodeAs<FieldDecl>("field");
    report(Field->getLocation(), "bit-field allocation order follows the target ABI and differs between big-endian AIX and little-endian Linux; review if the record is serialised, overlaid or shared");
  }
};

// Plain char is unsigned on AIX and signed on x86_64 Linux (unsigned on
// AArch64 Linux), so widening a plain char value can change it.
class CharSignedness final : public Hazard {
public:
  using Hazard::Hazard;
  void registerMatchers(MatchFinder *F) override {
    F->addMatcher(castExpr(hasCastKind(CK_IntegralCast), unless(isInTemplateInstantiation())).bind("cast"), this);
    F->addMatcher(arraySubscriptExpr(unless(isInTemplateInstantiation())).bind("subscript"), this);
  }
  // Report at the expansion of a macro (for example a ctype.h macro) when the
  // char operand itself is written in project code.
  void reportOperand(const SourceManager &SM, const Expr *Operand, SourceLocation Loc) {
    if (SM.isInSystemHeader(SM.getSpellingLoc(Operand->getBeginLoc()))) return;
    report(SM.getExpansionLoc(Loc), "plain char widened to a larger integer; its value differs where char signedness differs (unsigned on AIX, signed on x86_64 Linux)");
  }
  void check(const MatchFinder::MatchResult &R) override {
    ASTContext &C = *R.Context;
    if (const auto *Subscript = R.Nodes.getNodeAs<ArraySubscriptExpr>("subscript")) {
      const Expr *Index = Subscript->getIdx()->IgnoreParenImpCasts();
      if (plainChar(Index->getType()) && !constantIn(Index, C, 0, 127))
        reportOperand(*R.SourceManager, Index, Index->getBeginLoc());
      return;
    }
    const auto *Cast = R.Nodes.getNodeAs<CastExpr>("cast");
    const Expr *Source = Cast->getSubExpr();
    if (!plainChar(Source->getType()) || Cast->getType()->isBooleanType()) return;
    if (C.getTypeSize(Cast->getType()) <= C.getTypeSize(Source->getType())) return;
    // A constant character in the basic range has the same value either way.
    if (constantIn(Source, C, 0, 127)) return;
    if (inSwitchCondition(C, *Cast)) return;
    if (const auto *B = parentOperator(C, *Cast); B && B->isEqualityOp()) {
      const Expr *Other = B->getLHS()->IgnoreParenImpCasts() == Cast->IgnoreParenImpCasts() ||
                                  B->getLHS()->IgnoreParens() == Cast
                              ? B->getRHS()
                              : B->getLHS();
      if (constantIn(Other, C, 0, 127)) return;
    }
    reportOperand(*R.SourceManager, Source, Cast->getBeginLoc());
  }
};

class LongDouble final : public Hazard {
public:
  using Hazard::Hazard;
  void registerMatchers(MatchFinder *F) override {
    F->addMatcher(declaratorDecl(unless(isImplicit()), unless(isInstantiated())).bind("decl"), this);
    F->addMatcher(typedefNameDecl().bind("typedef"), this);
    F->addMatcher(floatLiteral(unless(isInTemplateInstantiation())).bind("literal"), this);
    F->addMatcher(explicitCastExpr(unless(isInTemplateInstantiation())).bind("cast"), this);
  }
  void check(const MatchFinder::MatchResult &R) override {
    const ASTContext &C = *R.Context;
    // Memoize per distinct (canonical) function type for this declaration:
    // a typedef chain of function-pointer types shares each level's type
    // between both parameters of the next, so searching it again at every
    // level above costs exponential time. No cycle guard is needed: types
    // are built bottom-up from earlier types, self-referential function
    // typedefs are invalid, and records (the only way to name a type still
    // being defined) are not recursed into below.
    std::map<const FunctionType *, bool> FunctionResults;
    std::function<bool(QualType)> isLongDouble = [&](QualType T) -> bool {
      T = element(C, T).getCanonicalType();
      if (T->isPointerType() || T->isReferenceType()) return isLongDouble(T->getPointeeType());
      if (const auto *Member = T->getAs<MemberPointerType>()) return isLongDouble(Member->getPointeeType());
      // Function types (including through function pointers): the return
      // type, and parameter types, may be long double.
      if (const auto *F = T->getAs<FunctionType>()) {
        if (auto It = FunctionResults.find(F); It != FunctionResults.end()) return It->second;
        bool Result = isLongDouble(F->getReturnType());
        if (!Result)
          if (const auto *Proto = dyn_cast<FunctionProtoType>(F))
            for (QualType Param : Proto->getParamTypes())
              if ((Result = isLongDouble(Param))) break;
        FunctionResults[F] = Result;
        return Result;
      }
      if (const auto *Complex = T->getAs<ComplexType>()) return isLongDouble(Complex->getElementType());
      const auto *B = T->getAs<BuiltinType>();
      return B && B->getKind() == BuiltinType::LongDouble;
    };
    const char *Message = "long double is a 128-bit double-double on AIX and 80-bit extended precision on x86_64 Linux (128-bit IEEE on AArch64); results and layout differ";
    if (const auto *D = R.Nodes.getNodeAs<DeclaratorDecl>("decl")) {
      QualType T = D->getType();
      if (const auto *Function = dyn_cast<FunctionDecl>(D)) T = Function->getReturnType();
      if (isLongDouble(T)) report(D->getLocation(), Message);
    } else if (const auto *T = R.Nodes.getNodeAs<TypedefNameDecl>("typedef")) {
      if (isLongDouble(T->getUnderlyingType())) report(T->getLocation(), Message);
    } else if (const auto *L = R.Nodes.getNodeAs<FloatingLiteral>("literal")) {
      if (isLongDouble(L->getType())) report(L->getLocation(), Message);
    } else if (const auto *Cast = R.Nodes.getNodeAs<ExplicitCastExpr>("cast")) {
      if (isLongDouble(Cast->getTypeAsWritten())) report(Cast->getBeginLoc(), Message);
    }
  }
};

// #pragma pack, #pragma align and #pragma options align, and packed or
// GNU/XL aligned attributes: record layout under compiler-specific control.
class Packing final : public Hazard {
  class Callback final : public PPCallbacks {
    Packing &Check;
    const SourceManager &SM;

  public:
    Callback(Packing &Check, const SourceManager &SM) : Check(Check), SM(SM) {}
    void PragmaDirective(SourceLocation Loc, PragmaIntroducerKind Introducer) override {
      if (Introducer != PIK_HashPragma || Loc.isMacroID()) return;
      bool Invalid = false;
      const char *Text = SM.getCharacterData(Loc, &Invalid);
      if (Invalid) return;
      // Build the logical line: a backslash-newline splice (translation
      // phase 2) joins physical lines, so it must not end the scan.
      std::string Logical;
      for (const char *P = Text; *P && *P != '\r' && *P != '\n'; ++P) {
        if (*P == '\\') {
          const char *Next = P + 1;
          if (*Next == '\r' || *Next == '\n') {
            ++Next;
            if (Next[-1] == '\r' && *Next == '\n') ++Next;
            P = Next - 1;
            continue;
          }
        }
        Logical += *P;
      }
      llvm::StringRef Line(Logical);
      Line = Line.drop_while([](char c) { return c == '#' || c == ' ' || c == '\t'; });
      if (!Line.consume_front("pragma")) return;
      Line = Line.ltrim();
      if (Line.starts_with("pack") || Line.starts_with("align") ||
          (Line.consume_front("options") && Line.ltrim().starts_with("align")))
        Check.report(Loc, "packing or alignment pragma changes record layout under compiler-specific rules that differ between XL C/C++ and GCC/Clang");
    }
  };

public:
  using Hazard::Hazard;
  void registerPPCallbacks(const SourceManager &SM, Preprocessor *PP, Preprocessor *) override {
    PP->addPPCallbacks(std::make_unique<Callback>(*this, SM));
  }
  void registerMatchers(MatchFinder *F) override {
    F->addMatcher(decl(anyOf(recordDecl(), fieldDecl()), unless(isImplicit())).bind("decl"), this);
  }
  void check(const MatchFinder::MatchResult &R) override {
    const auto *D = R.Nodes.getNodeAs<Decl>("decl");
    for (const auto *A : D->attrs()) {
      if (A->isImplicit()) continue;
      if (isa<PackedAttr>(A))
        report(A->getLocation(), "packed attribute removes padding; record layout and unaligned access behaviour differ between AIX and Linux targets");
      else if (const auto *Aligned = dyn_cast<AlignedAttr>(A); Aligned && !Aligned->isAlignas())
        report(A->getLocation(), "compiler-specific alignment attribute changes record layout; review against the Linux ABI");
    }
  }
};

const char *const AixHeaders[] = {"odmi.h", "sys/cfgodm.h", "sys/srcobj.h", "spc.h", "sys/errids.h",
                                  "sys/systemcfg.h", "sys/ldr.h", "sys/vminfo.h", "procinfo.h",
                                  "libperfstat.h", "sys/procfs.h"};
const char *const AixSignals[] = {"SIGDANGER", "SIGMIGRATE", "SIGPRE", "SIGVIRT", "SIGGRANT", "SIGRETRACT",
                                  "SIGSOUND", "SIGSAK", "SIGWAITING", "SIGCPUFAIL", "SIGKAP", "SIGMSG"};

// AIX-only interfaces: ODM, SRC, errlog, the run-time loader, system
// configuration, process tables and AIX-specific signals.
class AixApi final : public Hazard {
  class Callback final : public PPCallbacks {
    AixApi &Check;

  public:
    explicit Callback(AixApi &Check) : Check(Check) {}
    void InclusionDirective(SourceLocation HashLoc, const Token &, llvm::StringRef FileName, bool, CharSourceRange,
                            OptionalFileEntryRef, llvm::StringRef, llvm::StringRef, const Module *, bool,
                            SrcMgr::CharacteristicKind) override {
      for (const char *Header : AixHeaders)
        if (FileName == Header) Check.report(HashLoc, "AIX-only header; no Linux equivalent is provided");
    }
    void signal(const Token &Name) {
      if (const auto *Info = Name.getIdentifierInfo())
        for (const char *Signal : AixSignals)
          if (Info->getName() == Signal) Check.report(Name.getLocation(), "AIX-specific signal; it does not exist on Linux or has different semantics");
    }
    void MacroExpands(const Token &Name, const MacroDefinition &, SourceRange, const MacroArgs *) override { signal(Name); }
    void Ifdef(SourceLocation, const Token &Name, const MacroDefinition &) override { signal(Name); }
    void Ifndef(SourceLocation, const Token &Name, const MacroDefinition &) override { signal(Name); }
    void Defined(const Token &Name, const MacroDefinition &, SourceRange) override { signal(Name); }
  };

public:
  using Hazard::Hazard;
  void registerPPCallbacks(const SourceManager &, Preprocessor *PP, Preprocessor *) override {
    PP->addPPCallbacks(std::make_unique<Callback>(*this));
  }
  void registerMatchers(MatchFinder *F) override {
    F->addMatcher(callExpr(callee(functionDecl(matchesName("::(odm_[a-z_]+|src[a-z]+|addssys|delssys|chssys|getssys|errlog[a-z_]*|"
                                                           "load|unload|loadquery|loadbind|getprocs|getprocs64|getthrds|getthrds64|"
                                                           "vmgetinfo|perfstat_[a-z_]+|sysconfig|mntctl|getargs|getevars|swapqry|"
                                                           "lpar_get_info)$"))
                                       .bind("callee")))
                      .bind("call"),
                  this);
    F->addMatcher(declRefExpr(to(varDecl(hasName("::_system_configuration")))).bind("config"), this);
  }
  void check(const MatchFinder::MatchResult &R) override {
    if (const auto *Ref = R.Nodes.getNodeAs<DeclRefExpr>("config")) {
      report(Ref->getLocation(), "_system_configuration is an AIX-only system structure");
      return;
    }
    const auto *Call = R.Nodes.getNodeAs<CallExpr>("call");
    const auto *Callee = R.Nodes.getNodeAs<FunctionDecl>("callee");
    // A definition in this translation unit is the project's own function.
    if (Callee->hasBody() || !Callee->isExternC()) return;
    // Common names count only when declared by a system header.
    llvm::StringRef Name = Callee->getName();
    bool Generic = Name == "load" || Name == "unload" || Name.starts_with("src") || Name == "sysconfig";
    if (Generic && !R.SourceManager->isInSystemHeader(Callee->getLocation())) return;
    diag(Call->getExprLoc(), "call to AIX-only interface %0; no Linux equivalent is provided") << Callee;
  }
};

// Conditional compilation on AIX or XL compiler macros: the selected branch
// changes when the code is built for Linux.
class PlatformConditional final : public Hazard {
  class Callback final : public PPCallbacks {
    PlatformConditional &Check;
    void test(const Token &Name) {
      static const llvm::StringSet<> Names = {"_AIX", "_AIX32", "_AIX41", "_AIX43", "_AIX51", "_AIX52", "_AIX53",
                                              "_AIX61", "_AIX71", "_AIX72", "_AIX73", "__xlC__", "__xlc__", "__IBMC__",
                                              "__IBMCPP__", "__TOS_AIX__", "__64BIT__", "__ibmxl__", "__open_xl__"};
      if (const auto *Info = Name.getIdentifierInfo(); Info && Names.contains(Info->getName()))
        Check.report(Name.getLocation(), "conditional on an AIX or XL compiler macro; the selected code changes when built for Linux");
    }

  public:
    explicit Callback(PlatformConditional &Check) : Check(Check) {}
    void Ifdef(SourceLocation, const Token &Name, const MacroDefinition &) override { test(Name); }
    void Ifndef(SourceLocation, const Token &Name, const MacroDefinition &) override { test(Name); }
    void Elifdef(SourceLocation, const Token &Name, const MacroDefinition &) override { test(Name); }
    void Elifndef(SourceLocation, const Token &Name, const MacroDefinition &) override { test(Name); }
    void Defined(const Token &Name, const MacroDefinition &, SourceRange) override { test(Name); }
    void MacroExpands(const Token &Name, const MacroDefinition &, SourceRange, const MacroArgs *) override { test(Name); }
  };

public:
  using Hazard::Hazard;
  void registerPPCallbacks(const SourceManager &, Preprocessor *PP, Preprocessor *) override {
    PP->addPPCallbacks(std::make_unique<Callback>(*this));
  }
};

// ILP32 (32-bit AIX builds) versus LP64 (64-bit Linux): pointers stored in
// narrower integers, long narrowed implicitly, and long-typed record fields.
class IntegerModel final : public Hazard {
public:
  using Hazard::Hazard;
  void registerMatchers(MatchFinder *F) override {
    F->addMatcher(explicitCastExpr(hasCastKind(CK_PointerToIntegral), unless(isInTemplateInstantiation())).bind("pointer"), this);
    F->addMatcher(implicitCastExpr(hasCastKind(CK_IntegralCast), unless(isInTemplateInstantiation()),
                                   unless(hasParent(explicitCastExpr())))
                      .bind("narrow"),
                  this);
    F->addMatcher(fieldDecl(unless(isImplicit())).bind("field"), this);
  }
  void check(const MatchFinder::MatchResult &R) override {
    ASTContext &C = *R.Context;
    auto isLong = [](QualType T) {
      const auto *B = T.getCanonicalType()->getAs<BuiltinType>();
      return B && (B->getKind() == BuiltinType::Long || B->getKind() == BuiltinType::ULong);
    };
    if (const auto *Cast = R.Nodes.getNodeAs<ExplicitCastExpr>("pointer")) {
      QualType To = Cast->getType();
      if (To->isBooleanType()) return;
      if (C.getTypeSize(To) < C.getTypeSize(Cast->getSubExpr()->getType()))
        report(Cast->getBeginLoc(), "pointer converted to an integer narrower than a pointer; it truncates under the LP64 data model");
      else if (isa<BuiltinType>(Cast->getTypeAsWritten().getTypePtr()) && isLong(To))
        report(Cast->getBeginLoc(), "pointer stored in long; use intptr_t or uintptr_t so the width is defined by the platform");
    } else if (const auto *Cast = R.Nodes.getNodeAs<ImplicitCastExpr>("narrow")) {
      const Expr *Source = Cast->getSubExpr();
      if (!isLong(Source->getType()) || Cast->getType()->isBooleanType()) return;
      if (C.getTypeSize(Cast->getType()) >= C.getTypeSize(Source->getType())) return;
      Expr::EvalResult Value;
      // Suppress only when the constant survives conversion to the
      // destination type unchanged (for example 10L to int, but not
      // 4294967296L to int on LP64, which truncates to 0).
      if (!Source->isValueDependent() && Source->EvaluateAsInt(Value, C) &&
          fitsInType(Value.Val.getInt(), Cast->getType(), C))
        return;
      report(Cast->getBeginLoc(), "long implicitly narrowed; long is 32 bits in 32-bit AIX builds and 64 bits on LP64 Linux, so values can truncate");
    } else if (const auto *Field = R.Nodes.getNodeAs<FieldDecl>("field")) {
      // Only long spelled directly; fixed-width and platform typedefs are deliberate.
      QualType T = Field->getType();
      while (const auto *A = dyn_cast<ArrayType>(T.getTypePtr())) T = A->getElementType();
      if (isa<BuiltinType>(T.getTypePtr()) && isLong(T))
        report(Field->getLocation(), "long field changes size between ILP32 and LP64; review if the record is serialised, overlaid or shared");
    }
  }
};
} // namespace

void addChecks(clang::tidy::ClangTidyCheckFactories &Factories) {
  Factories.registerCheck<TypePunning>("port-hazard-type-punning");
  Factories.registerCheck<RawRecordIo>("port-hazard-raw-record-io");
  Factories.registerCheck<BitField>("port-hazard-bit-field");
  Factories.registerCheck<CharSignedness>("port-hazard-char-signedness");
  Factories.registerCheck<LongDouble>("port-hazard-long-double");
  Factories.registerCheck<Packing>("port-hazard-packing");
  Factories.registerCheck<AixApi>("port-hazard-aix-api");
  Factories.registerCheck<PlatformConditional>("port-hazard-platform-conditional");
  Factories.registerCheck<IntegerModel>("port-hazard-integer-model");
}
} // namespace safety::port
