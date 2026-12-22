//! Lowers the functions of cryptography, which are all in the runtime library (PRG-30, PRG-36).

use asterion_abi::RuntimeFunction;
use asterion_core::{CryptoOperation, Integer, Ty};
use asterion_mir::Value;

use crate::code::function::{Lowering, Valued};
use crate::problem::{Lowered, Problem};

impl Lowering<'_, '_> {
    /// A function of cryptography, with its arguments.
    pub(super) fn crypto(
        &mut self,
        operation: CryptoOperation,
        values: &[Valued],
    ) -> Lowered<Valued> {
        let bytes = Ty::Array(Box::new(Ty::Integer(Integer::U8)));
        let maybe = self.option_type(bytes.clone())?;
        let (runtime, ty) = match operation {
            CryptoOperation::Digest => (RuntimeFunction::CryptoDigest, bytes),
            CryptoOperation::Hmac => (RuntimeFunction::CryptoHmac, bytes),
            // The start and the end of a digest in parts have types of the library between them.
            CryptoOperation::DigestStart => (RuntimeFunction::CryptoDigestStart, bytes),
            CryptoOperation::DigestAdd => {
                let [digest, _] = values else {
                    return Err(Problem::Broken("`crypto_digest_add` without two arguments"));
                };
                (RuntimeFunction::CryptoDigestAdd, digest.ty.clone())
            }
            CryptoOperation::DigestEnd => (RuntimeFunction::CryptoDigestEnd, bytes),
            CryptoOperation::Seal => (RuntimeFunction::CryptoSeal, maybe),
            CryptoOperation::Open => (RuntimeFunction::CryptoOpen, maybe),
            CryptoOperation::PublicKey => (RuntimeFunction::CryptoPublicKey, maybe),
            CryptoOperation::Sign => (RuntimeFunction::CryptoSign, maybe),
            CryptoOperation::Verify => (RuntimeFunction::CryptoVerify, Ty::Bool),
            CryptoOperation::Agree => (RuntimeFunction::CryptoAgree, maybe),
            CryptoOperation::Hkdf => (RuntimeFunction::CryptoHkdf, maybe),
            CryptoOperation::SlowKey => (RuntimeFunction::CryptoSlowKey, maybe),
            CryptoOperation::Hide => (RuntimeFunction::CryptoHide, bytes),
            CryptoOperation::Same => (RuntimeFunction::CryptoSame, Ty::Bool),
        };
        let locals = values.iter().map(|value| value.local).collect();
        let made = self.assign("made", ty, Value::Runtime(runtime, locals))?;
        if operation == CryptoOperation::SlowKey {
            self.check_stop()?;
        }
        Ok(made)
    }
}
