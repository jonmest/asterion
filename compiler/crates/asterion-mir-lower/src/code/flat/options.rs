//! Lowering `Option` values whose payload is one non-null object pointer, so absent is zero.

use asterion_abi::NumberType;
use asterion_core::{Integer, Ty};
use asterion_mir::{Block, Class, Compared, Comparison, LocalId, Statement, TypeBit, Value};

use crate::code::function::{Lowering, Valued};
use crate::problem::{Lowered, Problem};
use crate::type_words::layout::Layout;
use crate::type_words::options::ImmediateOption;

impl Lowering<'_, '_> {
    /// The immediate form of a type, if it is an `Option` of an object that is never null.
    pub(crate) fn immediate_option(&self, ty: &Ty) -> Lowered<Option<ImmediateOption>> {
        let mut around = Vec::new();
        self.context.immediate_option(ty, &self.scope, &mut around)
    }

    /// 1 if the option uses its payload pointer or zero at run time, otherwise 0.
    pub(crate) fn option_immediate_condition(
        &mut self,
        option: &ImmediateOption,
    ) -> Lowered<LocalId> {
        let bit = match option.dynamic {
            None => return self.number(Ty::Bool, 1)?.local(),
            Some(bit) => bit,
        };
        let word_bits = match bit {
            TypeBit::Object | TypeBit::Closing => return self.number(Ty::Bool, 1)?.local(),
            TypeBit::Number | TypeBit::Nullable => {
                return self.number(Ty::Bool, 0)?.local();
            }
            TypeBit::From { types, bit } => TypeBit::From { types, bit },
        };
        let kind = self.assign("kind", Ty::Unit, Value::Types(vec![word_bits]))?;
        let one = self.number(Ty::Unit, 1)?;
        let object_bit = Value::Bits {
            operator: asterion_mir::BitOperator::And,
            number: NumberType::U64,
            left: kind.local()?,
            right: one.local()?,
        };
        let object = self.assign("object", Ty::Unit, object_bit)?;
        let zero = self.number(Ty::Unit, 0)?;
        let comparison = Value::Compare {
            operator: Comparison::NotEqual,
            compared: Compared::Word,
            left: object.local()?,
            right: zero.local()?,
        };
        self.assign("immediate", Ty::Bool, comparison)?.local()
    }

    /// For an option whose payload may be a type parameter: a local that is 1 if it is `Some`,
    /// and the local with its payload (zero when it is `None`).
    pub(crate) fn option_parts(
        &mut self,
        value: &Valued,
        option: &ImmediateOption,
    ) -> Lowered<(LocalId, LocalId)> {
        let value_local = value.local()?;
        let condition = self.option_immediate_condition(option)?;
        let is_some = self.local("some", Class::Number)?;
        self.emit(Statement::Declare(is_some));
        let payload = self.local_of("payload", &option.inner)?;
        self.emit(Statement::Declare(payload));

        let (immediate, ()) = self.block(|this| {
            let zero = this.number(Ty::Unit, 0)?;
            let some = Value::Compare {
                operator: Comparison::NotEqual,
                compared: Compared::Word,
                left: value_local,
                right: zero.local()?,
            };
            let some = this.assign("is some", Ty::Bool, some)?;
            this.emit(Statement::Set(is_some, some.local()?));
            this.emit(Statement::Set(payload, value_local));
            Ok(())
        })?;

        let inner = option.inner.clone();
        let (regular, ()) = self.block(|this| {
            let u16 = Ty::Integer(Integer::U16);
            let tag = this.assign("tag", u16.clone(), Value::Tag(value_local))?;
            let wanted = this.number(u16, u64::from(option.some_tag))?;
            let some = Value::Compare {
                operator: Comparison::Equal,
                compared: Compared::Number(NumberType::U16),
                left: tag.local()?,
                right: wanted.local()?,
            };
            let some = this.assign("is some", Ty::Bool, some)?;
            this.emit(Statement::Set(is_some, some.local()?));
            let absent = this.assign("absent", inner.clone(), Value::Absent)?;
            this.emit(Statement::Set(payload, absent.local()?));
            let inner_for_field = inner.clone();
            let (then, ()) = this.block(|this| {
                let field =
                    this.assign("some value", inner_for_field, Value::Field(value_local, 0))?;
                this.emit(Statement::Set(payload, field.local()?));
                Ok(())
            })?;
            this.emit(Statement::If {
                condition: some.local()?,
                then,
                otherwise: Block::default(),
            });
            Ok(())
        })?;

        self.emit(Statement::If {
            condition,
            then: immediate,
            otherwise: regular,
        });
        Ok((is_some, payload))
    }

    /// Creates an option of a dynamic payload, with the payload local when it is `Some`.
    pub(crate) fn option_dynamic_created(
        &mut self,
        ty: &Ty,
        option: &ImmediateOption,
        field: Option<LocalId>,
    ) -> Lowered<Valued> {
        let condition = self.option_immediate_condition(option)?;
        let result = self.local_of("created", ty)?;
        self.emit(Statement::Declare(result));

        let ty_here = ty.clone();
        let (immediate, ()) = self.block(|this| {
            match field {
                Some(field) => this.emit(Statement::Set(result, field)),
                None => {
                    let absent = this.assign("none", ty_here, Value::Absent)?;
                    this.emit(Statement::Set(result, absent.local()?));
                }
            }
            Ok(())
        })?;

        let ty_regular = ty.clone();
        let tag = option.some_tag;
        let (regular, ()) = self.block(|this| {
            let made = match field {
                Some(field) => {
                    let local = this.local_of("some", &ty_regular)?;
                    this.emit(Statement::Let(
                        local,
                        Value::New {
                            tag,
                            fields: vec![field],
                        },
                    ));
                    local
                }
                None => {
                    let empty = this.context.empty_variant(option.none_tag)?;
                    let made = this.assign("none", ty_regular, Value::Static(empty))?;
                    made.local()?
                }
            };
            this.emit(Statement::Set(result, made));
            Ok(())
        })?;

        self.emit(Statement::If {
            condition,
            then: immediate,
            otherwise: regular,
        });
        Ok(Valued::one(result, ty.clone()))
    }

    /// Converts an `Option` that the runtime library made as an object of its own into the
    /// representation of its type: the payload or zero when the payload is a non-null object.
    pub(crate) fn option_from_regular(&mut self, raw: Valued, option_ty: &Ty) -> Lowered<Valued> {
        let layout = self.context.layout_of(option_ty, &self.scope)?;
        match layout {
            Layout::NullableObject => {
                let info = self
                    .immediate_option(option_ty)?
                    .ok_or(Problem::Broken("an optional object without an option type"))?;
                let result = self.local_of("option", option_ty)?;
                self.emit(Statement::Declare(result));
                let raw_local = raw.local()?;
                self.option_unwrap_into(raw_local, option_ty, &info, result)?;
                Ok(Valued::one(result, option_ty.clone()))
            }
            Layout::DynamicOption => {
                let info = self
                    .immediate_option(option_ty)?
                    .ok_or(Problem::Broken("a dynamic option without an option type"))?;
                let condition = self.option_immediate_condition(&info)?;
                let result = self.local_of("option", option_ty)?;
                self.emit(Statement::Declare(result));
                let raw_local = raw.local()?;
                let (immediate, ()) = self.block(|this| {
                    this.option_unwrap_into(raw_local, option_ty, &info, result)?;
                    Ok(())
                })?;
                let (regular, ()) = self.block(|this| {
                    this.emit(Statement::Set(result, raw_local));
                    Ok(())
                })?;
                self.emit(Statement::If {
                    condition,
                    then: immediate,
                    otherwise: regular,
                });
                Ok(Valued::one(result, option_ty.clone()))
            }
            _ => Ok(raw),
        }
    }

    /// Puts the payload of a regular option object into `result`, or zero when it is `None`.
    fn option_unwrap_into(
        &mut self,
        raw: LocalId,
        option_ty: &Ty,
        info: &ImmediateOption,
        result: LocalId,
    ) -> Lowered<()> {
        let u16 = Ty::Integer(Integer::U16);
        let tag = self.assign("tag", u16.clone(), Value::Tag(raw))?;
        let wanted = self.number(u16, u64::from(info.some_tag))?;
        let some = Value::Compare {
            operator: Comparison::Equal,
            compared: Compared::Number(NumberType::U16),
            left: tag.local()?,
            right: wanted.local()?,
        };
        let some = self.assign("is some", Ty::Bool, some)?;
        let inner = info.inner.clone();
        let (then, ()) = self.block(|this| {
            let field = this.assign("some value", inner, Value::Field(raw, 0))?;
            this.emit(Statement::Set(result, field.local()?));
            Ok(())
        })?;
        let option_ty = option_ty.clone();
        let (otherwise, ()) = self.block(|this| {
            let absent = this.assign("none", option_ty, Value::Absent)?;
            this.emit(Statement::Set(result, absent.local()?));
            Ok(())
        })?;
        self.emit(Statement::If {
            condition: some.local()?,
            then,
            otherwise,
        });
        Ok(())
    }
}
