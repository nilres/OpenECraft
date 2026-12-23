//! The sandbox of WASM plugins (roadmap 2.13, ADR 0018): a module gets a request as bytes and answers with bytes.
//!
//! The module is given nothing to import, so it has no way to files, the network, a clock or random numbers: one that
//! asks for any of them is refused when it is opened. Every request runs in an instance of its own, within a budget of
//! fuel (counted instructions, never the clock) and of memory. An answer therefore depends on the module and the request
//! alone and is the same on every computer and in the browser, as the queries that keep it need
//! (`docs/architecture/queries.md`).
//!
//! A module exports `memory`, `oec_alloc(len: i32) -> i32`, which gives the address the host writes a request to, and
//! `oec_request(address: i32, len: i32) -> i64`, which answers it: the address of the answer in the upper 32 bits, its
//! length in the lower ones.

use wasmi::errors::{ErrorKind, InstantiationError, MemoryError};
use wasmi::{CompilationMode, Config, EnforcedLimits, Engine, Linker, Module, Store, StoreLimits, StoreLimitsBuilder, TrapCode, TypedFunc, TypedResumableCall, WasmParams, WasmResults};

/// What a module may use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The size of the module in bytes.
    pub module: usize,
    /// The memory of an instance in bytes, the request and the answer in it.
    pub memory: usize,
    /// The fuel of a request, about one unit per instruction.
    pub fuel: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { module: 16 << 20, memory: 512 << 20, fuel: 50_000_000_000 }
    }
}

/// Fuel given at a time: between two portions the host looks whether the request was cancelled.
const PORTION: u64 = 10_000_000;

/// Entries of the tables of an instance (the functions it calls through pointers).
const MAX_TABLE: usize = 100_000;

/// Why a module is refused or a request has no answer. No text for the user: the caller words it in their language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The module is larger than [`Limits::module`].
    TooLarge,
    /// Not a WebAssembly module this host runs, with the reason of the runtime.
    Invalid(String),
    /// The module asks for functions of the host (`module.name`), which has none for it.
    Imports(Vec<String>),
    /// An export of the interface is missing, has another type or answered an address outside the memory.
    Interface(&'static str),
    /// [`Limits::fuel`] is used up.
    Fuel,
    /// More memory than [`Limits::memory`] was asked for.
    Memory,
    /// The caller cancelled the request.
    Cancelled,
    /// The module stopped by itself, as a panic does, with the reason of the runtime.
    Stopped(String),
}

/// A module, checked and compiled once and then asked any number of times, from several threads if the caller likes.
pub struct Sandbox {
    module: Module,
    limits: Limits,
}

impl Sandbox {
    /// Checks and compiles the module `wasm` (the binary format).
    pub fn open(wasm: &[u8], limits: Limits) -> Result<Sandbox, Error> {
        if wasm.len() > limits.module {
            return Err(Error::TooLarge);
        }
        let mut config = Config::default();
        // Compiled as a whole here: compiled at the first call, a function would cost that request fuel the next one keeps.
        config.consume_fuel(true).compilation_mode(CompilationMode::Eager).enforced_limits(EnforcedLimits::strict());
        let module = Module::new(&Engine::new(&config), wasm).map_err(|e| Error::Invalid(e.to_string()))?;
        let imports: Vec<String> = module.imports().map(|i| format!("{}.{}", i.module(), i.name())).collect();
        if !imports.is_empty() {
            return Err(Error::Imports(imports));
        }
        let sandbox = Sandbox { module, limits };
        // An instance shows whether the exports have their types.
        sandbox.start()?;
        Ok(sandbox)
    }

    /// The answer to `request`; `cancelled` is asked again and again while the module runs.
    pub fn ask(&self, request: &[u8], cancelled: &dyn Fn() -> bool) -> Result<Vec<u8>, Error> {
        if request.len() > self.limits.memory {
            return Err(Error::Memory);
        }
        let len = u32::try_from(request.len()).map_err(|_| Error::Memory)?;
        let mut run = self.start()?;
        let address = run.call(run.alloc, len, cancelled)?;
        run.memory.write(&mut run.store, address as usize, request).map_err(|_| Error::Interface(ALLOC))?;
        let answer = run.call(run.request, (address, len), cancelled)?;
        let (start, len) = ((answer >> 32) as usize, (answer & 0xffff_ffff) as usize);
        run.memory.data(&run.store).get(start..).and_then(|m| m.get(..len)).map(<[u8]>::to_vec).ok_or(Error::Interface(REQUEST))
    }

    fn start(&self) -> Result<Run, Error> {
        let limits = StoreLimitsBuilder::new().memory_size(self.limits.memory).table_elements(MAX_TABLE).instances(1).memories(1).trap_on_grow_failure(true).build();
        let mut store = Store::new(self.module.engine(), limits);
        store.limiter(|l| l);
        // A start function gets one portion: it cannot be interrupted.
        let portion = self.limits.fuel.min(PORTION);
        store.set_fuel(portion).map_err(failure)?;
        let instance = Linker::new(self.module.engine()).instantiate_and_start(&mut store, &self.module).map_err(failure)?;
        let memory = instance.get_memory(&store, MEMORY).ok_or(Error::Interface(MEMORY))?;
        let alloc = instance.get_typed_func(&store, ALLOC).map_err(|_| Error::Interface(ALLOC))?;
        let request = instance.get_typed_func(&store, REQUEST).map_err(|_| Error::Interface(REQUEST))?;
        Ok(Run { store, memory, alloc, request, fuel: self.limits.fuel - portion })
    }
}

const MEMORY: &str = "memory";
const ALLOC: &str = "oec_alloc";
const REQUEST: &str = "oec_request";

/// An instance answering one request.
struct Run {
    store: Store<StoreLimits>,
    memory: wasmi::Memory,
    alloc: TypedFunc<u32, u32>,
    request: TypedFunc<(u32, u32), u64>,
    /// The fuel of the request not yet given to the store.
    fuel: u64,
}

impl Run {
    fn call<P: WasmParams, R: WasmResults>(&mut self, f: TypedFunc<P, R>, params: P, cancelled: &dyn Fn() -> bool) -> Result<R, Error> {
        let mut state = f.call_resumable(&mut self.store, params).map_err(failure)?;
        loop {
            state = match state {
                TypedResumableCall::Finished(result) => return Ok(result),
                // No function of the host is there to fail.
                TypedResumableCall::HostTrap(trap) => return Err(Error::Stopped(trap.host_error().to_string())),
                TypedResumableCall::OutOfFuel(paused) => {
                    if cancelled() {
                        return Err(Error::Cancelled);
                    }
                    let left = self.store.get_fuel().map_err(failure)?;
                    // One instruction may need more than a portion (a large block of memory filled).
                    let portion = PORTION.max(paused.required_fuel()).min(self.fuel);
                    if left + portion < paused.required_fuel() || portion == 0 {
                        return Err(Error::Fuel);
                    }
                    self.fuel -= portion;
                    self.store.set_fuel(left + portion).map_err(failure)?;
                    paused.resume(&mut self.store).map_err(failure)?
                }
            };
        }
    }
}

fn failure(e: wasmi::Error) -> Error {
    match (e.as_trap_code(), e.kind()) {
        (Some(TrapCode::OutOfFuel), _) => Error::Fuel,
        (Some(TrapCode::GrowthOperationLimited | TrapCode::OutOfSystemMemory), _) => Error::Memory,
        (_, ErrorKind::Instantiation(InstantiationError::FailedToInstantiateMemory(MemoryError::ResourceLimiterDeniedAllocation | MemoryError::OutOfSystemMemory))) => Error::Memory,
        _ => Error::Stopped(e.to_string()),
    }
}

#[cfg(test)]
mod tests;
