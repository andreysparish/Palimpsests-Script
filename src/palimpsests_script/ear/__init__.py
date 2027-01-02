"""An actor that listens: it is handed sound and writes down what is said in it.

`python -m palimpsests_script.ear <description.json>`. See `actor` for
what the description says and `hearing` for the models that listen.
"""

from .actor import EarActor, main, read_config

__all__ = ["EarActor", "main", "read_config"]
