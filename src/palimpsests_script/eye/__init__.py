"""An actor that looks: it is handed a picture and says what is in it.

`python -m palimpsests_script.eye <description.json>`. See `actor` for
what the description says and `sight` for the models that look.
"""

from .actor import EyeActor, main, read_config

__all__ = ["EyeActor", "main", "read_config"]
