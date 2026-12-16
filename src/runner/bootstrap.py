import builtins
import importlib
import importlib.util
import inspect
import json
import os
import pathlib
import sys
import traceback


def _fallback_exec_task(*dargs, **dkwargs):
    if len(dargs) == 1 and callable(dargs[0]) and not dkwargs:
        return dargs[0]

    def _decorator(fn):
        return fn

    return _decorator


def _install_builtin_fallbacks():
    if not hasattr(builtins, "exec_task"):
        builtins.exec_task = _fallback_exec_task
    if not hasattr(builtins, "FilePath"):
        builtins.FilePath = str
    if not hasattr(builtins, "DirPath"):
        builtins.DirPath = str


def _decode_arg(item):
    kind, val = item["type"], item["value"]
    if kind == "none":
        return None
    if kind == "int":
        return int(val)
    if kind == "float":
        return float(val)
    if kind == "complex":
        return complex(float(val[0]), float(val[1]))
    if kind == "bytes":
        return bytes.fromhex(val)
    if kind == "path":
        return pathlib.Path(val)
    if kind == "list":
        return [_decode_arg(x) for x in val]
    return val


def _load_target_module(script_path):
    script_dir = os.path.dirname(script_path)
    stem = os.path.splitext(os.path.basename(script_path))[0]

    pkg_parts = []
    cur = script_dir
    while os.path.isfile(os.path.join(cur, "__init__.py")):
        pkg_parts.append(os.path.basename(cur))
        parent = os.path.dirname(cur)
        if parent == cur:
            break
        cur = parent

    if pkg_parts:
        pkg_parts.reverse()
        sys.path.insert(0, cur)
        if script_dir not in sys.path:
            sys.path.insert(1, script_dir)
        parts = pkg_parts if stem == "__init__" else [*pkg_parts, stem]
        return importlib.import_module(".".join(parts))

    sys.path.insert(0, script_dir)
    spec = importlib.util.spec_from_file_location(stem, script_path)
    if spec is None or spec.loader is None:
        raise ImportError(f"Cannot load module from {script_path}")
    module = importlib.util.module_from_spec(spec)
    sys.modules[stem] = module
    spec.loader.exec_module(module)
    return module


def _invoke_callable(func, args):
    try:
        sig = inspect.signature(func)
        params = [
            p
            for p in sig.parameters.values()
            if p.kind
            not in (inspect.Parameter.VAR_POSITIONAL, inspect.Parameter.VAR_KEYWORD)
        ]
    except (ValueError, TypeError):
        params = []

    if (
        any(p.kind == inspect.Parameter.KEYWORD_ONLY for p in params)
        and len(args) == len(params)
    ):
        pos_args = []
        kw_args = {}
        for param, val in zip(params, args):
            if param.kind == inspect.Parameter.KEYWORD_ONLY:
                kw_args[param.name] = val
            else:
                pos_args.append(val)
        result = func(*pos_args, **kw_args)
    else:
        result = func(*args)

    if inspect.iscoroutine(result):
        import asyncio

        result = asyncio.run(result)
    return result


def _main():
    payload = json.load(sys.stdin)
    result_path = payload["result_path"]
    try:
        _install_builtin_fallbacks()
        script_path = os.path.abspath(payload["script_path"])
        args = [_decode_arg(a) for a in payload["args"]]
        module = _load_target_module(script_path)
        func = getattr(module, payload["function_name"])
        outcome = {"ok": str(_invoke_callable(func, args))}
    except BaseException:
        outcome = {"err": traceback.format_exc()}

    with open(result_path, "w", encoding="utf-8") as f:
        json.dump(outcome, f)


_main()
